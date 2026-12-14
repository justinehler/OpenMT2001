//! End-to-end mid-game reconnect and read-only spectator tests over real
//! loopback workers, `Adapter`, `Synchronization`, and `TestSession`.
use super::*;
use crate::executable::release::Release;
use crate::network::{
    Frame, JoinRole, Message, codec,
    lobby::{
        Action, Settings, Snapshot,
        worker::{Handle, Open, ReconnectCredentials, Update},
    },
    snapshot_transfer::{CompletedSnapshot, RejectReason},
    synchronization::{Synchronization, sample},
};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(15);

fn until(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(2));
    }
}

fn wait_update(handle: &Handle, mut accept: impl FnMut(&Update) -> bool) -> Update {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(update) = handle.poll() {
            if accept(&update) {
                return update;
            }
            if let Update::Failed(error) = update {
                panic!("worker failed unexpectedly: {error}");
            }
        }
        assert!(Instant::now() < deadline, "timed out waiting for update");
        thread::sleep(Duration::from_millis(2));
    }
}

fn wait_snapshot(handle: &Handle) -> CompletedSnapshot {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(snapshot) = handle.poll_snapshot() {
            return snapshot;
        }
        if let Some(Update::Failed(error)) = handle.poll() {
            panic!("worker failed while awaiting snapshot: {error}");
        }
        assert!(Instant::now() < deadline, "timed out waiting for snapshot");
        thread::sleep(Duration::from_millis(2));
    }
}

fn wait_rejected(handle: &Handle) -> RejectReason {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(reason) = handle.rejected_reason() {
            return reason;
        }
        if let Some(Update::Failed(error)) = handle.poll() {
            panic!("expected structured RejectReason, got Failed: {error}");
        }
        assert!(Instant::now() < deadline, "timed out waiting for rejection");
        thread::sleep(Duration::from_millis(2));
    }
}

fn test_settings() -> Settings {
    Settings {
        name: b"Reconnect Test".to_vec(),
        level: 300001,
        parameter_bits: 10000f32.to_bits(),
        difficulty: 1,
        map: b"demo.lua".to_vec(),
        map_checksum: 0,
        release: Release::V1_4,
    }
}

fn test_content() -> crate::network::Content {
    crate::network::Content {
        level: 300001,
        parameter_bits: 10000f32.to_bits(),
        difficulty: 1,
        map_checksum: 0,
        fingerprint: [7; 32],
    }
}

fn token_names() -> [Vec<u8>; 10] {
    std::array::from_fn(|i| format!("AI {i}").into_bytes())
}

/// Start a 2-human playing session and return `(host, address, lobby_snapshot, client, client_slot, creds)`.
fn start_two_human_session() -> (
    Handle,
    SocketAddr,
    Snapshot,
    Handle,
    u8,
    ReconnectCredentials,
) {
    let host = Handle::open_isolated(
        Open::Host {
            address: "127.0.0.1:0".parse().unwrap(),
            snapshot: Snapshot::host(test_settings(), b"Host".to_vec(), 0).unwrap(),
            token_names: token_names(),
        },
        None,
    )
    .unwrap();
    let Update::Lobby(initial) = wait_update(&host, |u| matches!(u, Update::Lobby(_))) else {
        unreachable!()
    };
    let address = initial.address;
    let probe = Handle::open_isolated(Open::Probe(address), None).unwrap();
    let Update::Probed(selection) = wait_update(&probe, |u| matches!(u, Update::Probed(_))) else {
        unreachable!()
    };
    drop(probe);

    let client = Handle::open_isolated(
        Open::Join {
            selection,
            name: b"Guest 1".to_vec(),
            token: 1,
            release: Release::V1_4,
        },
        None,
    )
    .unwrap();
    let Update::Lobby(client_view) = wait_update(&client, |u| matches!(u, Update::Lobby(_))) else {
        unreachable!()
    };
    let client_slot = client_view.local_peer;
    assert_eq!(client_view.role(), JoinRole::Player);
    client.action(Action::Ready).unwrap();
    let Update::Lobby(ready_view) = wait_update(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.start_enabled()),
    ) else {
        unreachable!()
    };
    let frozen_lobby = ready_view.snapshot;

    let mut creds = None;
    until("reconnect credentials", || {
        creds = client.reconnect_credentials();
        creds.is_some()
    });
    let creds = creds.unwrap();
    assert_eq!(creds.slot, client_slot);
    assert_eq!(creds.name, b"Guest 1");
    assert_ne!(creds.token, [0; 16]);

    host.action(Action::Start).unwrap();
    wait_update(&host, |u| matches!(u, Update::Prepare(_)));
    let content = test_content();
    host.prepared(Ok(content)).unwrap();
    wait_update(&client, |u| matches!(u, Update::Prepare(_)));
    client.prepared(Ok(content)).unwrap();
    wait_update(&host, |u| matches!(u, Update::Validated));
    wait_update(&client, |u| matches!(u, Update::Validated));
    (host, address, frozen_lobby, client, client_slot, creds)
}

/// Serialize deterministic `TestSession` state (clock, categories, buildings,
/// businesses, pause, tasks, players, live command queue) into opaque bytes
/// matching the same pattern as `session_save`. Exceeds `snapshot_transfer::CHUNK`
/// so every transfer exercises multi-chunk framing and SHA-256 verification.
fn serialize_test_session(session: &TestSession) -> Vec<u8> {
    let mut out = Vec::with_capacity(64 * 1024);
    for word in session.world.clock.calendar {
        out.extend_from_slice(&word.to_le_bytes());
    }
    for word in session.world.clock.timing {
        out.extend_from_slice(&word.to_le_bytes());
    }
    for category in &session.world.city.categories {
        out.extend_from_slice(category);
    }
    out.extend_from_slice(&(session.world.city.buildings.len() as u32).to_le_bytes());
    for building in &session.world.city.buildings {
        out.extend_from_slice(building);
    }
    out.extend_from_slice(&(session.world.city.ledgers.businesses.len() as u32).to_le_bytes());
    for business in &session.world.city.ledgers.businesses {
        out.extend_from_slice(business);
    }
    out.extend_from_slice(&session.world.city.pause.bytes);
    out.extend_from_slice(&(session.tasks.len() as u32).to_le_bytes());
    for task in &session.tasks {
        out.extend_from_slice(task);
    }
    out.extend_from_slice(&(session.roster.manager.players.len() as u32).to_le_bytes());
    for player in &session.roster.manager.players {
        out.extend_from_slice(&player.reference.to_le_bytes());
        out.extend_from_slice(&(player.bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&player.bytes);
    }
    let queued = session.queue.snapshot().unwrap();
    out.extend_from_slice(&(queued.len() as u32).to_le_bytes());
    for (domain, due, packet_due, direct, command) in queued {
        out.push(match domain {
            scheduler::ClockDomain::Total => 0,
            scheduler::ClockDomain::Normal => 1,
        });
        out.extend_from_slice(&due.to_le_bytes());
        out.extend_from_slice(&packet_due.to_le_bytes());
        out.push(u8::from(direct));
        match command {
            live_commands::Command::PropertyTransfer {
                category,
                owner,
                amount,
            } => {
                out.push(1);
                out.extend_from_slice(&category.to_le_bytes());
                out.push(*owner);
                out.extend_from_slice(&amount.to_le_bytes());
            }
            _ => panic!("unexpected queued command in test snapshot"),
        }
    }
    assert!(
        out.len() > crate::network::snapshot_transfer::CHUNK * 4,
        "snapshot should exercise multi-chunk transfer"
    );
    out
}

/// Restore deterministic `TestSession` state from bytes produced by `serialize_test_session`.
fn restore_test_session(
    image: &crate::pe::PeImage<'_>,
    board: &crate::board::Board,
    bytes: &[u8],
) -> TestSession {
    let mut at = 0usize;
    let take = |at: &mut usize, n: usize| -> &[u8] {
        let slice = &bytes[*at..*at + n];
        *at += n;
        slice
    };
    let word = |at: &mut usize| -> u32 { u32::from_le_bytes(take(at, 4).try_into().unwrap()) };

    let mut session = TestSession::new(image, board);
    for slot in &mut session.world.clock.calendar {
        *slot = word(&mut at);
    }
    for slot in &mut session.world.clock.timing {
        *slot = word(&mut at);
    }
    for category in &mut session.world.city.categories {
        category.copy_from_slice(take(&mut at, 380));
    }
    let building_count = word(&mut at) as usize;
    assert_eq!(building_count, session.world.city.buildings.len());
    for building in &mut session.world.city.buildings {
        building.copy_from_slice(take(&mut at, 916));
    }
    let business_count = word(&mut at) as usize;
    assert_eq!(business_count, session.world.city.ledgers.businesses.len());
    for business in &mut session.world.city.ledgers.businesses {
        business.copy_from_slice(take(&mut at, 544));
    }
    session
        .world
        .city
        .pause
        .bytes
        .copy_from_slice(take(&mut at, 9));
    let task_count = word(&mut at) as usize;
    session.tasks = Vec::with_capacity(task_count);
    for _ in 0..task_count {
        session.tasks.push(take(&mut at, 20).try_into().unwrap());
    }
    let player_count = word(&mut at) as usize;
    session.roster.manager.players.clear();
    for _ in 0..player_count {
        let reference = word(&mut at);
        let len = word(&mut at) as usize;
        let pbytes = take(&mut at, len).to_vec();
        session.roster.manager.players.push(player_manager::Player {
            reference,
            bytes: pbytes,
            auxiliaries: vec![],
        });
    }
    session
        .roster
        .collect_accounts(&mut session.world.city)
        .unwrap();
    session.queue = Default::default();
    let queued_count = word(&mut at) as usize;
    for _ in 0..queued_count {
        let domain = match take(&mut at, 1)[0] {
            0 => scheduler::ClockDomain::Total,
            1 => scheduler::ClockDomain::Normal,
            other => panic!("bad domain {other}"),
        };
        let due = word(&mut at);
        let packet_due = word(&mut at);
        let direct = take(&mut at, 1)[0] != 0;
        let kind = take(&mut at, 1)[0];
        let command = match kind {
            1 => {
                let category = i16::from_le_bytes(take(&mut at, 2).try_into().unwrap());
                let owner = take(&mut at, 1)[0];
                let amount = i32::from_le_bytes(take(&mut at, 4).try_into().unwrap());
                live_commands::Command::PropertyTransfer {
                    category,
                    owner,
                    amount,
                }
            }
            other => panic!("unexpected command kind {other}"),
        };
        session
            .queue
            .restore_queued(command, domain, due, packet_due, direct);
    }
    assert_eq!(at, bytes.len(), "trailing snapshot bytes");
    session
}

/// Advance one peer by one tick, handling `Adapter::poll`, `remove_departed`,
/// `reach_ceiling`, and periodic `sample::capture` at multiples of 200.
fn step_peer(
    worker: &Handle,
    adapter: &mut Adapter,
    sync: &mut Synchronization,
    session: &mut TestSession,
    image: &crate::pe::PeImage<'_>,
    board: &crate::board::Board,
    roads: &crate::traffic::road::runtime::RoadTraffic,
) {
    let tick = session.world.clock.timing[0];
    adapter
        .pump(
            worker,
            tick,
            &mut session.queue,
            &mut session.world.city.categories,
            Targets::default(),
            &mut session.world.city.pause,
            &mut session.tasks,
        )
        .unwrap();
    if adapter.is_host() {
        adapter
            .remove_departed(
                worker,
                &session.roster.manager.players,
                &mut session.queue,
                &mut session.world.city.categories,
                tick,
            )
            .unwrap();
    }
    let active = crate::network::synchronization::active_humans(&session.roster.manager.players);
    sync.pump(
        worker,
        active,
        &mut session.world.city.pause,
        &mut session.tasks,
    )
    .unwrap();
    if adapter.has_pending_snapshots() {
        return;
    }
    session.controls.network_enabled = true;
    session.controls.network_override = adapter.is_host();
    session.controls.deadline = adapter.deadline();
    let prev_tick = session.world.clock.timing[0];
    session.tick_with(image, board, |event, clock, city, _, controls, tasks| {
        adapter.reach_ceiling(
            worker,
            event,
            clock.timing[0],
            controls,
            &mut city.pause,
            tasks,
        )?;
        Ok(())
    });
    let now_tick = session.world.clock.timing[0];
    if now_tick != prev_tick && now_tick.is_multiple_of(200) {
        sync.capture(
            worker,
            now_tick,
            &mut session.world.city,
            roads,
            &session.roster.manager.players,
        )
        .unwrap();
    }
}

fn assert_worlds_identical(
    host: &mut TestSession,
    other: &mut TestSession,
    roads: &crate::traffic::road::runtime::RoadTraffic,
) {
    assert_eq!(host.world.clock.timing, other.world.clock.timing);
    assert_eq!(host.world.clock.calendar, other.world.clock.calendar);
    assert_eq!(host.world.city.categories, other.world.city.categories);
    assert_eq!(host.world.city.buildings, other.world.city.buildings);
    assert_eq!(
        host.world.city.ledgers.businesses,
        other.world.city.ledgers.businesses
    );
    assert_eq!(
        host.roster.manager.players.len(),
        other.roster.manager.players.len()
    );
    for (hp, op) in host
        .roster
        .manager
        .players
        .iter()
        .zip(&other.roster.manager.players)
    {
        assert_eq!(hp.bytes, op.bytes);
    }
    let tick = (host.world.clock.timing[0] / 200) * 200;
    let hs = sample::capture(
        0,
        tick,
        &mut host.world.city,
        roads,
        &host.roster.manager.players,
    )
    .unwrap();
    let os = sample::capture(
        0,
        tick,
        &mut other.world.city,
        roads,
        &other.roster.manager.players,
    )
    .unwrap();
    assert_eq!(hs.sums, os.sums);
    assert_eq!(hs.round, os.round);
    assert_eq!(hs.precision, os.precision);
    assert_eq!(hs.available, os.available);
}

#[test]
fn mid_game_reconnect_resumes_lockstep_with_zero_desyncs() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let roads = empty_roads(&image);

    let (host, _address, frozen_lobby, client, client_slot, creds) = start_two_human_session();
    let hb = host.bind_world(1).unwrap();
    let cb = client.bind_world(2).unwrap();
    let owners = vec![Some(0), Some(client_slot)];
    let mut host_adapter = Adapter::new(hb, true, 0, owners.clone()).unwrap();
    // The grace every production host holds a lost seat for: this match runs
    // well inside it, so the lost player's seat is still theirs on return.
    host_adapter.hold_seats_for_reconnect();
    assert_eq!(host_adapter.reconnect_grace_ticks, RECONNECT_GRACE_TICKS);
    assert_eq!(RECONNECT_GRACE_TICKS, 25 * 60);
    let mut host_sync = Synchronization::new(hb, true, 0, owners.clone()).unwrap();
    let mut client_adapter = Adapter::new(cb, false, client_slot, owners.clone()).unwrap();
    let mut client_sync = Synchronization::new(cb, false, client_slot, owners).unwrap();

    let mut host_session = TestSession::new(&image, &board);
    let mut client_session = TestSession::new(&image, &board);
    host_session.world.clock.timing[0] = 0;
    client_session.world.clock.timing[0] = 0;

    // Submit initial commands from both Host (owner 1) and Player 1 (owner 2).
    host_adapter
        .submit(
            &host,
            live_commands::Command::PropertyTransfer {
                category: 5,
                owner: 1,
                amount: 400,
            },
            &mut host_session.queue,
            &mut host_session.world.city.categories,
            Targets::default(),
            0,
        )
        .unwrap();
    client_adapter
        .submit(
            &client,
            live_commands::Command::PropertyTransfer {
                category: 7,
                owner: 2,
                amount: 550,
            },
            &mut client_session.queue,
            &mut client_session.world.city.categories,
            Targets::default(),
            0,
        )
        .unwrap();

    // Advance both peers cleanly past tick 200 and verify initial StateSample matches.
    until("initial sync to tick 210", || {
        if host_session.world.clock.timing[0] < 210 {
            step_peer(
                &host,
                &mut host_adapter,
                &mut host_sync,
                &mut host_session,
                &image,
                &board,
                &roads,
            );
        } else {
            let active = crate::network::synchronization::active_humans(
                &host_session.roster.manager.players,
            );
            host_sync
                .pump(
                    &host,
                    active,
                    &mut host_session.world.city.pause,
                    &mut host_session.tasks,
                )
                .unwrap();
        }
        if client_session.world.clock.timing[0] < 210 {
            step_peer(
                &client,
                &mut client_adapter,
                &mut client_sync,
                &mut client_session,
                &image,
                &board,
                &roads,
            );
        }
        host_session.world.clock.timing[0] == 210
            && client_session.world.clock.timing[0] == 210
            && host_sync.samples.comparisons.count >= 1
    });
    assert_eq!(host_sync.samples.status.mismatch_count, 0);
    assert_eq!(host_session.world.city.categories[5][5], 1);
    assert_eq!(host_session.world.city.categories[7][5], 2);
    assert_worlds_identical(&mut host_session, &mut client_session, &roads);

    // Player 1 disconnects mid-match.
    drop(client);
    until("host observes Player 1 disconnect", || {
        host_adapter
            .pump(
                &host,
                host_session.world.clock.timing[0],
                &mut host_session.queue,
                &mut host_session.world.city.categories,
                Targets::default(),
                &mut host_session.world.city.pause,
                &mut host_session.tasks,
            )
            .unwrap();
        host_adapter.connection_ended(1)
    });

    // Host continues advancing ticks cleanly while Player 1 is disconnected,
    // including a command at tick 250 and an in-flight command at tick 305 (due 330)
    // that crosses the reconnect snapshot boundary at tick 320.
    while host_session.world.clock.timing[0] < 320 {
        let tick = host_session.world.clock.timing[0];
        if tick == 250 {
            host_adapter
                .submit(
                    &host,
                    live_commands::Command::PropertyTransfer {
                        category: 9,
                        owner: 1,
                        amount: 700,
                    },
                    &mut host_session.queue,
                    &mut host_session.world.city.categories,
                    Targets::default(),
                    tick,
                )
                .unwrap();
        }
        if tick == 305 {
            host_adapter
                .submit(
                    &host,
                    live_commands::Command::PropertyTransfer {
                        category: 11,
                        owner: 1,
                        amount: 850,
                    },
                    &mut host_session.queue,
                    &mut host_session.world.city.categories,
                    Targets::default(),
                    tick,
                )
                .unwrap();
        }
        step_peer(
            &host,
            &mut host_adapter,
            &mut host_sync,
            &mut host_session,
            &image,
            &board,
            &roads,
        );
    }
    // Player 1's seat is still active during the reconnect grace window.
    assert_eq!(host_session.roster.manager.players[1].bytes[0x10], 1);
    assert_eq!(host_session.world.city.categories[9][5], 1);
    // The tick-305 command (due 330) has not applied yet; it is in the live queue.
    assert_eq!(host_session.world.city.categories[11][5], 0);

    // Player 1 reconnects mid-match with its valid session-scoped reconnect token!
    let reconnected = Handle::open_isolated(Open::Reconnect(creds), None).unwrap();
    let mut snapshot_target = None;
    until(
        "host receives SnapshotNeeded for reconnecting Player 1",
        || {
            host_adapter
                .pump(
                    &host,
                    host_session.world.clock.timing[0],
                    &mut host_session.queue,
                    &mut host_session.world.city.categories,
                    Targets::default(),
                    &mut host_session.world.city.pause,
                    &mut host_session.tasks,
                )
                .unwrap();
            snapshot_target = host_adapter.next_snapshot_request();
            snapshot_target.is_some()
        },
    );
    let conn = snapshot_target.unwrap();
    assert_eq!(conn.slot(), client_slot);
    assert!(!conn.is_spectator());
    // Host holds the clean tick boundary (320) until the snapshot is delivered.
    assert!(host_adapter.has_pending_snapshots());
    assert!(!host_adapter.connection_ended(1));

    // Host serializes deterministic world state at tick 320 and delivers it.
    let snapshot_bytes = serialize_test_session(&host_session);
    host_adapter
        .deliver_snapshot(
            &host,
            conn,
            host_session.world.clock.timing[0],
            frozen_lobby,
            snapshot_bytes,
        )
        .unwrap();
    assert!(!host_adapter.has_pending_snapshots());

    // Reconnecting Player 1 receives verified multi-chunk snapshot and restores exact world.
    let completed = wait_snapshot(&reconnected);
    assert_eq!(completed.header.slot, client_slot);
    assert_eq!(completed.header.tick, 320);
    assert_eq!(completed.header.next_commit, host_adapter.next_commit());
    assert_eq!(completed.header.deadline, host_adapter.deadline());
    assert!(completed.header.next_request >= 1);

    let mut resumed_session = restore_test_session(&image, &board, &completed.bytes);
    let rcb = reconnected.bind_world(3).unwrap();
    let mut resumed_adapter = Adapter::from_snapshot(rcb, &completed.header).unwrap();
    let mut resumed_sync = Synchronization::from_snapshot(rcb, &completed.header).unwrap();

    // Both Host and reconnected Player 1 submit new commands after reconnect!
    let mut submitted_post_reconnect = false;
    until(
        "both peers advance in lockstep to tick 450 with tick-400 sample",
        || {
            if !submitted_post_reconnect && host_session.world.clock.timing[0] == 340 {
                submitted_post_reconnect = true;
                host_adapter
                    .submit(
                        &host,
                        live_commands::Command::PropertyTransfer {
                            category: 13,
                            owner: 1,
                            amount: 600,
                        },
                        &mut host_session.queue,
                        &mut host_session.world.city.categories,
                        Targets::default(),
                        340,
                    )
                    .unwrap();
                resumed_adapter
                    .submit(
                        &reconnected,
                        live_commands::Command::PropertyTransfer {
                            category: 14,
                            owner: 2,
                            amount: 650,
                        },
                        &mut resumed_session.queue,
                        &mut resumed_session.world.city.categories,
                        Targets::default(),
                        resumed_session.world.clock.timing[0],
                    )
                    .unwrap();
            }
            if host_session.world.clock.timing[0] < 450 {
                step_peer(
                    &host,
                    &mut host_adapter,
                    &mut host_sync,
                    &mut host_session,
                    &image,
                    &board,
                    &roads,
                );
            } else {
                let active = crate::network::synchronization::active_humans(
                    &host_session.roster.manager.players,
                );
                host_sync
                    .pump(
                        &host,
                        active,
                        &mut host_session.world.city.pause,
                        &mut host_session.tasks,
                    )
                    .unwrap();
            }
            if resumed_session.world.clock.timing[0] < 450 {
                step_peer(
                    &reconnected,
                    &mut resumed_adapter,
                    &mut resumed_sync,
                    &mut resumed_session,
                    &image,
                    &board,
                    &roads,
                );
            }
            host_session.world.clock.timing[0] == 450
                && resumed_session.world.clock.timing[0] == 450
                && host_sync.samples.comparisons.count >= 2
        },
    );

    // Zero desyncs across the entire session including post-reconnect tick 400!
    assert_eq!(host_sync.samples.status.mismatch_count, 0);
    // In-flight tick-305 command AND both post-reconnect commands applied on both peers.
    assert_eq!(host_session.world.city.categories[11][5], 1);
    assert_eq!(resumed_session.world.city.categories[11][5], 1);
    assert_eq!(host_session.world.city.categories[13][5], 1);
    assert_eq!(resumed_session.world.city.categories[13][5], 1);
    assert_eq!(host_session.world.city.categories[14][5], 2);
    assert_eq!(resumed_session.world.city.categories[14][5], 2);
    assert_worlds_identical(&mut host_session, &mut resumed_session, &roads);
    assert!(!reconnected.host_lost());
    assert!(!host.host_lost());
}

#[test]
fn reconnect_rejects_occupied_slot_wrong_token_wrong_name_eliminated_seat_and_ended_match() {
    let (host, _address, _frozen_lobby, client, client_slot, creds) = start_two_human_session();
    let hb = host.bind_world(1).unwrap();
    let _cb = client.bind_world(2).unwrap();

    // 1. Occupied slot: valid and wrong tokens get the very same answer while
    // Player 1 is STILL connected, so a stranger cannot tell which was right.
    let dup = Handle::open_isolated(Open::Reconnect(creds.clone()), None).unwrap();
    assert_eq!(wait_rejected(&dup), RejectReason::InvalidToken);
    drop(dup);
    let mut wrong_while_occupied = creds.clone();
    wrong_while_occupied.token[7] ^= 0x40;
    let dup = Handle::open_isolated(Open::Reconnect(wrong_while_occupied), None).unwrap();
    assert_eq!(wait_rejected(&dup), RejectReason::InvalidToken);
    drop(dup);
    // Active client and host remain healthy and connected.
    host.validate_binding(hb).unwrap();
    assert!(!client.host_lost());

    // Now disconnect Player 1 so the slot is unoccupied.
    drop(client);
    until("host observes disconnect", || {
        host.gameplay_owner().connections_ended(hb).unwrap()
    });

    // 2. Wrong token -> InvalidToken.
    let mut bad_token = creds.clone();
    bad_token.token[0] ^= 0xff;
    let attempt = Handle::open_isolated(Open::Reconnect(bad_token), None).unwrap();
    assert_eq!(wait_rejected(&attempt), RejectReason::InvalidToken);
    drop(attempt);

    // 3. Wrong player name -> InvalidToken.
    let mut bad_name = creds.clone();
    bad_name.name = b"Impostor".to_vec();
    let attempt = Handle::open_isolated(Open::Reconnect(bad_name), None).unwrap();
    assert_eq!(wait_rejected(&attempt), RejectReason::InvalidToken);
    drop(attempt);

    // 4. Wrong session id -> InvalidToken.
    let mut bad_session = creds.clone();
    bad_session.session[0] ^= 0xff;
    let attempt = Handle::open_isolated(Open::Reconnect(bad_session), None).unwrap();
    assert_eq!(wait_rejected(&attempt), RejectReason::InvalidToken);
    drop(attempt);

    // 5. Eliminated seat -> SeatEliminated.
    host.mark_seat_eliminated(hb, client_slot).unwrap();
    let attempt = Handle::open_isolated(Open::Reconnect(creds.clone()), None).unwrap();
    assert_eq!(wait_rejected(&attempt), RejectReason::SeatEliminated);
    drop(attempt);

    // 6. Ended match -> MatchEnded.
    host.mark_match_ended(hb).unwrap();
    let attempt = Handle::open_isolated(Open::Reconnect(creds), None).unwrap();
    assert_eq!(wait_rejected(&attempt), RejectReason::MatchEnded);
    drop(attempt);
}

/// Failed reconnect attempts from one address against one seat run out, after
/// which even the right token is turned away from that address.
#[test]
fn repeated_failed_reconnects_from_one_address_are_turned_away_per_seat() {
    let (host, _address, _frozen_lobby, client, client_slot, creds) = start_two_human_session();
    let hb = host.bind_world(1).unwrap();
    let _cb = client.bind_world(2).unwrap();
    drop(client);
    until("host observes disconnect", || {
        host.gameplay_owner().connections_ended(hb).unwrap()
    });
    // The right token still works while the budget lasts (spend it all below).
    let mut wrong = creds.clone();
    wrong.token[0] ^= 0xff;
    for _ in 0..6 {
        let attempt = Handle::open_isolated(Open::Reconnect(wrong.clone()), None).unwrap();
        assert_eq!(wait_rejected(&attempt), RejectReason::InvalidToken);
    }
    let attempt = Handle::open_isolated(Open::Reconnect(creds), None).unwrap();
    assert_eq!(wait_rejected(&attempt), RejectReason::InvalidToken);
    assert!(client_slot > 0);
    host.validate_binding(hb).unwrap();
}

#[test]
fn mid_game_spectator_syncs_rejects_command_injection_and_disconnect_does_not_disrupt_players() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let roads = empty_roads(&image);

    let (host, address, frozen_lobby, client, client_slot, _creds) = start_two_human_session();
    let hb = host.bind_world(1).unwrap();
    let cb = client.bind_world(2).unwrap();
    let owners = vec![Some(0), Some(client_slot)];
    let mut host_adapter = Adapter::new(hb, true, 0, owners.clone()).unwrap();
    let mut host_sync = Synchronization::new(hb, true, 0, owners.clone()).unwrap();
    let mut client_adapter = Adapter::new(cb, false, client_slot, owners.clone()).unwrap();
    let mut client_sync = Synchronization::new(cb, false, client_slot, owners).unwrap();

    let mut host_session = TestSession::new(&image, &board);
    let mut client_session = TestSession::new(&image, &board);
    host_session.world.clock.timing[0] = 0;
    client_session.world.clock.timing[0] = 0;

    host_adapter
        .submit(
            &host,
            live_commands::Command::PropertyTransfer {
                category: 3,
                owner: 1,
                amount: 300,
            },
            &mut host_session.queue,
            &mut host_session.world.city.categories,
            Targets::default(),
            0,
        )
        .unwrap();

    // Advance both active players to tick 220 before spectator joins mid-game.
    until("players reach tick 220", || {
        if host_session.world.clock.timing[0] < 220 {
            step_peer(
                &host,
                &mut host_adapter,
                &mut host_sync,
                &mut host_session,
                &image,
                &board,
                &roads,
            );
        }
        if client_session.world.clock.timing[0] < 220 {
            step_peer(
                &client,
                &mut client_adapter,
                &mut client_sync,
                &mut client_session,
                &image,
                &board,
                &roads,
            );
        }
        host_session.world.clock.timing[0] == 220 && client_session.world.clock.timing[0] == 220
    });

    // Mid-game spectator joins!
    let spectator = Handle::open_isolated(
        Open::Spectate {
            address,
            name: b"Observer".to_vec(),
            release: Release::V1_4,
        },
        None,
    )
    .unwrap();
    assert_eq!(spectator.role(), JoinRole::Spectator);

    let mut spec_conn = None;
    until(
        "host receives SnapshotNeeded for mid-game spectator",
        || {
            host_adapter
                .pump(
                    &host,
                    host_session.world.clock.timing[0],
                    &mut host_session.queue,
                    &mut host_session.world.city.categories,
                    Targets::default(),
                    &mut host_session.world.city.pause,
                    &mut host_session.tasks,
                )
                .unwrap();
            spec_conn = host_adapter.next_snapshot_request();
            spec_conn.is_some()
        },
    );
    let spec_conn = spec_conn.unwrap();
    assert!(spec_conn.is_spectator());
    assert_eq!(host.spectator_count().unwrap(), 1);
    // Player company rows are untouched (still exactly 2 humans).
    assert_eq!(frozen_lobby.capacity().0, 2);

    let snapshot_bytes = serialize_test_session(&host_session);
    host_adapter
        .deliver_snapshot(
            &host,
            spec_conn,
            host_session.world.clock.timing[0],
            frozen_lobby.clone(),
            snapshot_bytes,
        )
        .unwrap();

    let completed = wait_snapshot(&spectator);
    assert!(crate::network::is_spectator_slot(completed.header.slot));
    assert_eq!(completed.header.tick, 220);
    assert_eq!(completed.header.next_request, 0);

    let mut spec_session = restore_test_session(&image, &board, &completed.bytes);
    let sb = spectator.bind_world(4).unwrap();
    let mut spec_adapter = Adapter::from_snapshot(sb, &completed.header).unwrap();
    let mut spec_sync = Synchronization::from_snapshot(sb, &completed.header).unwrap();
    assert!(spec_adapter.is_spectator());
    assert!(spec_sync.is_spectator());

    // 1. Client-side spectator command injection is rejected fail-closed.
    assert!(
        spec_adapter
            .submit(
                &spectator,
                live_commands::Command::PropertyTransfer {
                    category: 15,
                    owner: 1,
                    amount: 999,
                },
                &mut spec_session.queue,
                &mut spec_session.world.city.categories,
                Targets::default(),
                220,
            )
            .is_err()
    );
    assert!(
        spectator
            .send_gameplay(
                sb,
                None,
                Message::CommandRequest(Request::transfer(
                    0,
                    Transfer {
                        category: 15,
                        owner: 1,
                        amount: 999,
                        due: 0,
                    },
                )),
            )
            .is_err()
    );

    // 2. Wire-level adversarial spectator command injection over raw TCP is
    // rejected fail-closed by the host and drops ONLY that malicious spectator!
    {
        let mut rogue = TcpStream::connect_timeout(&address, WAIT).unwrap();
        rogue.set_read_timeout(Some(WAIT)).unwrap();
        rogue.set_write_timeout(Some(WAIT)).unwrap();
        let hello = codec::encode(&Frame {
            session: [0; 16],
            sequence: 0,
            message: Message::SpectatorHello {
                name: b"RogueSpec".to_vec(),
                release: Release::V1_4,
            },
        })
        .unwrap();
        rogue.write_all(&hello).unwrap();
        let mut header = [0u8; codec::HEADER + 2];
        rogue.read_exact(&mut header).unwrap();
        let welcome = codec::decode(&header).unwrap();
        assert!(matches!(
            welcome.message,
            Message::SpectatorWelcome { playing: true, .. }
        ));
        until("rogue spectator adopted", || {
            host.spectator_count().unwrap() == 2
        });
        let injected = codec::encode(&Frame {
            session: welcome.session,
            sequence: 0,
            message: Message::CommandRequest(Request::transfer(
                0,
                Transfer {
                    category: 20,
                    owner: 1,
                    amount: 1234,
                    due: 0,
                },
            )),
        })
        .unwrap();
        rogue.write_all(&injected).unwrap();
        // Host rejects the rogue spectator and frees its slot without touching
        // any player or the honest spectator.
        until("host drops rogue spectator", || {
            host.spectator_count().unwrap() == 1
        });
        // Discard any pending SnapshotNeeded emitted for the dropped rogue spectator.
        host_adapter
            .pump(
                &host,
                host_session.world.clock.timing[0],
                &mut host_session.queue,
                &mut host_session.world.city.categories,
                Targets::default(),
                &mut host_session.world.city.pause,
                &mut host_session.tasks,
            )
            .unwrap();
        while let Some(pending) = host_adapter.next_snapshot_request() {
            let _ = host_adapter.reject_snapshot(&host, pending);
        }
    }

    // Advance Host, Player 1, and Spectator 1 together through tick 420 with live commands.
    let mut sent_mid = false;
    until("host, player 1, and spectator reach tick 420", || {
        if !sent_mid && host_session.world.clock.timing[0] == 260 {
            sent_mid = true;
            host_adapter
                .submit(
                    &host,
                    live_commands::Command::PropertyTransfer {
                        category: 16,
                        owner: 1,
                        amount: 450,
                    },
                    &mut host_session.queue,
                    &mut host_session.world.city.categories,
                    Targets::default(),
                    260,
                )
                .unwrap();
            client_adapter
                .submit(
                    &client,
                    live_commands::Command::PropertyTransfer {
                        category: 17,
                        owner: 2,
                        amount: 500,
                    },
                    &mut client_session.queue,
                    &mut client_session.world.city.categories,
                    Targets::default(),
                    client_session.world.clock.timing[0],
                )
                .unwrap();
        }
        if host_session.world.clock.timing[0] < 420 {
            step_peer(
                &host,
                &mut host_adapter,
                &mut host_sync,
                &mut host_session,
                &image,
                &board,
                &roads,
            );
        }
        if client_session.world.clock.timing[0] < 420 {
            step_peer(
                &client,
                &mut client_adapter,
                &mut client_sync,
                &mut client_session,
                &image,
                &board,
                &roads,
            );
        }
        if spec_session.world.clock.timing[0] < 420 {
            step_peer(
                &spectator,
                &mut spec_adapter,
                &mut spec_sync,
                &mut spec_session,
                &image,
                &board,
                &roads,
            );
        }
        host_session.world.clock.timing[0] == 420
            && client_session.world.clock.timing[0] == 420
            && spec_session.world.clock.timing[0] == 420
    });

    // Spectator matches Host and Player 1 byte-for-byte with 0 desyncs, and
    // the rogue injected command on category 20 never took effect!
    assert_eq!(host_session.world.city.categories[20][5], 0);
    assert_eq!(host_session.world.city.categories[16][5], 1);
    assert_eq!(spec_session.world.city.categories[16][5], 1);
    assert_eq!(host_session.world.city.categories[17][5], 2);
    assert_eq!(spec_session.world.city.categories[17][5], 2);
    assert_eq!(host_sync.samples.status.mismatch_count, 0);
    assert_worlds_identical(&mut host_session, &mut client_session, &roads);
    assert_worlds_identical(&mut host_session, &mut spec_session, &roads);
    assert_eq!(
        spec_sync.samples.retained(400).unwrap().sums,
        host_sync.samples.retained(400).unwrap().sums
    );

    // 3. Spectator disconnects: never disrupts active players and frees the slot.
    drop(spectator);
    until("host frees spectator slot", || {
        host.spectator_count().unwrap() == 0
    });
    assert!(!host_adapter.connection_ended(0));
    assert!(!host_adapter.connection_ended(1));
    assert_eq!(host.waiting_peer(), None);
    assert_eq!(host.silent_peer(), None);

    // Active players continue seamlessly past tick 460!
    until("active players continue to tick 460", || {
        if host_session.world.clock.timing[0] < 460 {
            step_peer(
                &host,
                &mut host_adapter,
                &mut host_sync,
                &mut host_session,
                &image,
                &board,
                &roads,
            );
        }
        if client_session.world.clock.timing[0] < 460 {
            step_peer(
                &client,
                &mut client_adapter,
                &mut client_sync,
                &mut client_session,
                &image,
                &board,
                &roads,
            );
        }
        host_session.world.clock.timing[0] == 460 && client_session.world.clock.timing[0] == 460
    });
    assert_eq!(host_session.roster.manager.players[1].bytes[0x10], 1);
    assert_worlds_identical(&mut host_session, &mut client_session, &roads);
    assert!(!host.host_lost());
    assert!(!client.host_lost());
}

#[test]
fn spectator_limit_and_lobby_spectator_do_not_occupy_slots_or_block_start() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let roads = empty_roads(&image);

    let host = Handle::open_isolated(
        Open::Host {
            address: "127.0.0.1:0".parse().unwrap(),
            snapshot: Snapshot::host(test_settings(), b"Host".to_vec(), 0).unwrap(),
            token_names: token_names(),
        },
        None,
    )
    .unwrap();
    host.set_max_spectators(2).unwrap();
    let Update::Lobby(initial) = wait_update(&host, |u| matches!(u, Update::Lobby(_))) else {
        unreachable!()
    };
    let address = initial.address;
    let probe = Handle::open_isolated(Open::Probe(address), None).unwrap();
    let Update::Probed(selection) = wait_update(&probe, |u| matches!(u, Update::Probed(_))) else {
        unreachable!()
    };
    drop(probe);

    // Join 1 human player.
    let client = Handle::open_isolated(
        Open::join_with_role(
            selection.clone(),
            b"Guest 1".to_vec(),
            1,
            Release::V1_4,
            JoinRole::Player,
        ),
        None,
    )
    .unwrap();
    let Update::Lobby(client_view) = wait_update(&client, |u| matches!(u, Update::Lobby(_))) else {
        unreachable!()
    };
    let client_slot = client_view.local_peer;
    client.action(Action::Ready).unwrap();
    let Update::Lobby(ready_view) = wait_update(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.start_enabled()),
    ) else {
        unreachable!()
    };

    // Join 2 spectators in the open lobby via JoinRole::Spectator.
    let spec1 = Handle::open_isolated(
        Open::join_with_role(
            selection.clone(),
            b"Spec 1".to_vec(),
            0,
            Release::V1_4,
            JoinRole::Spectator,
        ),
        None,
    )
    .unwrap();
    let Update::Lobby(spec1_view) = wait_update(&spec1, |u| matches!(u, Update::Lobby(_))) else {
        unreachable!()
    };
    assert_eq!(spec1_view.role(), JoinRole::Spectator);
    assert_eq!(spec1_view.snapshot.capacity().0, 2);

    let spec2 = Handle::open_isolated(
        Open::join_with_role(
            selection.clone(),
            b"Spec 2".to_vec(),
            0,
            Release::V1_4,
            JoinRole::Spectator,
        ),
        None,
    )
    .unwrap();
    let Update::Lobby(spec2_view) = wait_update(&spec2, |u| matches!(u, Update::Lobby(_))) else {
        unreachable!()
    };
    assert_eq!(spec2_view.role(), JoinRole::Spectator);
    assert_eq!(host.spectator_count().unwrap(), 2);

    // A 3rd spectator exceeds max_spectators (2) -> SpectatorsFull!
    let spec3 = Handle::open_isolated(
        Open::join_with_role(
            selection,
            b"Spec 3".to_vec(),
            0,
            Release::V1_4,
            JoinRole::Spectator,
        ),
        None,
    )
    .unwrap();
    assert_eq!(wait_rejected(&spec3), RejectReason::SpectatorsFull);
    drop(spec3);

    // Drop spec2: slot frees up immediately.
    drop(spec2);
    until("spec2 slot freed", || host.spectator_count().unwrap() == 1);

    // Start the match without waiting for spec1 (spectators never block Start!).
    host.action(Action::Start).unwrap();
    wait_update(&host, |u| matches!(u, Update::Prepare(_)));
    let content = test_content();
    host.prepared(Ok(content)).unwrap();
    wait_update(&client, |u| matches!(u, Update::Prepare(_)));
    client.prepared(Ok(content)).unwrap();
    wait_update(&host, |u| matches!(u, Update::Validated));
    wait_update(&client, |u| matches!(u, Update::Validated));

    let hb = host.bind_world(1).unwrap();
    let cb = client.bind_world(2).unwrap();
    let owners = vec![Some(0), Some(client_slot)];
    let mut host_adapter = Adapter::new(hb, true, 0, owners.clone()).unwrap();
    let mut host_sync = Synchronization::new(hb, true, 0, owners.clone()).unwrap();
    let mut client_adapter = Adapter::new(cb, false, client_slot, owners.clone()).unwrap();
    let mut client_sync = Synchronization::new(cb, false, client_slot, owners).unwrap();
    let mut host_session = TestSession::new(&image, &board);
    let mut client_session = TestSession::new(&image, &board);
    host_session.world.clock.timing[0] = 0;
    client_session.world.clock.timing[0] = 0;

    // Lobby-joined spec1 automatically receives SnapshotNeeded once host binds world!
    let mut spec_conn = None;
    until("host receives SnapshotNeeded for lobby spectator", || {
        host_adapter
            .pump(
                &host,
                0,
                &mut host_session.queue,
                &mut host_session.world.city.categories,
                Targets::default(),
                &mut host_session.world.city.pause,
                &mut host_session.tasks,
            )
            .unwrap();
        spec_conn = host_adapter.next_snapshot_request();
        spec_conn.is_some()
    });
    let spec_conn = spec_conn.unwrap();
    assert!(spec_conn.is_spectator());
    host_adapter
        .deliver_snapshot(
            &host,
            spec_conn,
            0,
            ready_view.snapshot,
            serialize_test_session(&host_session),
        )
        .unwrap();

    let completed = wait_snapshot(&spec1);
    let mut spec_session = restore_test_session(&image, &board, &completed.bytes);
    let sb = spec1.bind_world(3).unwrap();
    let mut spec_adapter = Adapter::from_snapshot(sb, &completed.header).unwrap();
    let mut spec_sync = Synchronization::from_snapshot(sb, &completed.header).unwrap();

    host_adapter
        .submit(
            &host,
            live_commands::Command::PropertyTransfer {
                category: 4,
                owner: 1,
                amount: 250,
            },
            &mut host_session.queue,
            &mut host_session.world.city.categories,
            Targets::default(),
            0,
        )
        .unwrap();

    until(
        "host, player, and lobby spectator reach tick 60 in sync",
        || {
            if host_session.world.clock.timing[0] < 60 {
                step_peer(
                    &host,
                    &mut host_adapter,
                    &mut host_sync,
                    &mut host_session,
                    &image,
                    &board,
                    &roads,
                );
            }
            if client_session.world.clock.timing[0] < 60 {
                step_peer(
                    &client,
                    &mut client_adapter,
                    &mut client_sync,
                    &mut client_session,
                    &image,
                    &board,
                    &roads,
                );
            }
            if spec_session.world.clock.timing[0] < 60 {
                step_peer(
                    &spec1,
                    &mut spec_adapter,
                    &mut spec_sync,
                    &mut spec_session,
                    &image,
                    &board,
                    &roads,
                );
            }
            host_session.world.clock.timing[0] == 60
                && client_session.world.clock.timing[0] == 60
                && spec_session.world.clock.timing[0] == 60
        },
    );
    assert_eq!(spec_session.world.city.categories[4][5], 1);
    assert_worlds_identical(&mut host_session, &mut client_session, &roads);
    assert_worlds_identical(&mut host_session, &mut spec_session, &roads);
}

#[test]
fn hashed_password_handshake_loopback_players_spectators_and_reconnect() {
    let lobby_snapshot = || Snapshot::host(test_settings(), b"Host".to_vec(), 0).unwrap();
    let wait_lobby = |handle: &Handle| {
        let Update::Lobby(view) = wait_update(handle, |u| matches!(u, Update::Lobby(_))) else {
            unreachable!()
        };
        view
    };
    let wait_probe = |handle: &Handle| {
        let Update::Probed(sel) = wait_update(handle, |u| matches!(u, Update::Probed(_))) else {
            unreachable!()
        };
        sel
    };
    let wait_prepare = |handle: &Handle| {
        let Update::Prepare(ticket) = wait_update(handle, |u| matches!(u, Update::Prepare(_)))
        else {
            unreachable!()
        };
        ticket
    };
    let wait_validated = |handle: &Handle| {
        let _ = wait_update(handle, |u| matches!(u, Update::Validated));
    };

    // 1. Passwordless host remains 100% identical to existing protocol (direct Welcome, no AuthChallenge).
    let open_host = Handle::open_isolated(
        Open::Host {
            address: "127.0.0.1:0".parse().unwrap(),
            snapshot: lobby_snapshot(),
            token_names: token_names(),
        },
        None,
    )
    .unwrap();
    let open_addr = wait_lobby(&open_host).address;
    {
        let mut raw = std::net::TcpStream::connect(open_addr).unwrap();
        raw.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let hello = codec::encode(&Frame {
            session: [0; 16],
            sequence: 0,
            message: Message::Hello,
        })
        .unwrap();
        raw.write_all(&hello).unwrap();
        let mut hdr = [0u8; codec::HEADER];
        raw.read_exact(&mut hdr).unwrap();
        let len = u32::from_le_bytes(hdr[8..12].try_into().unwrap()) as usize;
        let mut buf = hdr.to_vec();
        buf.resize(codec::HEADER + len, 0);
        raw.read_exact(&mut buf[codec::HEADER..]).unwrap();
        let reply = codec::decode(&buf).unwrap();
        assert!(
            matches!(reply.message, Message::Welcome { .. }),
            "passwordless host must send Welcome directly, got {:?}",
            reply.message
        );
    }
    drop(open_host);

    // 2. Password-protected host issues random per-connection AuthChallenge and never accepts plaintext.
    let secret = "boardwalk-park-place-2001";
    let host = Handle::open_isolated(
        Open::Host {
            address: "127.0.0.1:0".parse().unwrap(),
            snapshot: lobby_snapshot(),
            token_names: token_names(),
        }
        .with_password(secret.as_bytes()),
        None,
    )
    .unwrap();
    let addr = wait_lobby(&host).address;

    // Read-only Probe still returns metadata so server browsers can list the lobby.
    let probe = Handle::open_isolated(Open::Probe(addr), None).unwrap();
    let selection = wait_probe(&probe);

    // Raw TCP verification: host responds to Hello with AuthChallenge (never Welcome),
    // and two separate connections receive distinct random nonces.
    let mut nonces = Vec::new();
    for _ in 0..2 {
        let mut raw = std::net::TcpStream::connect(addr).unwrap();
        raw.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let hello = codec::encode(&Frame {
            session: [0; 16],
            sequence: 0,
            message: Message::Hello,
        })
        .unwrap();
        raw.write_all(&hello).unwrap();
        let mut hdr = [0u8; codec::HEADER];
        raw.read_exact(&mut hdr).unwrap();
        let len = u32::from_le_bytes(hdr[8..12].try_into().unwrap()) as usize;
        let mut buf = hdr.to_vec();
        buf.resize(codec::HEADER + len, 0);
        raw.read_exact(&mut buf[codec::HEADER..]).unwrap();
        let reply = codec::decode(&buf).unwrap();
        let Message::AuthChallenge { nonce } = reply.message else {
            panic!("expected AuthChallenge, got {:?}", reply.message);
        };
        assert_ne!(nonce, [0; 16]);
        nonces.push(nonce);
    }
    assert_ne!(nonces[0], nonces[1], "per-connection nonces must be unique");

    // 3. Missing password rejected with RejectReason::WrongPassword.
    let no_pw = Handle::open_isolated(
        Open::Join {
            selection: selection.clone(),
            name: b"NoPassword".to_vec(),
            token: 1,
            release: Release::V1_4,
        },
        None,
    )
    .unwrap();
    assert_eq!(wait_rejected(&no_pw), RejectReason::WrongPassword);

    // 4. Wrong password rejected with RejectReason::WrongPassword.
    let bad_pw = Handle::open_isolated(
        Open::Join {
            selection: selection.clone(),
            name: b"BadPassword".to_vec(),
            token: 1,
            release: Release::V1_4,
        }
        .with_password(b"wrong-pass"),
        None,
    )
    .unwrap();
    assert_eq!(wait_rejected(&bad_pw), RejectReason::WrongPassword);

    // 5. Wrong password spectator rejected with RejectReason::WrongPassword.
    let bad_spec = Handle::open_isolated(
        Open::Spectate {
            address: addr,
            name: b"BadSpec".to_vec(),
            release: Release::V1_4,
        }
        .with_password(b"wrong-pass"),
        None,
    )
    .unwrap();
    assert_eq!(wait_rejected(&bad_spec), RejectReason::WrongPassword);

    // 6. Correct password player joins and receives ReconnectCredentials.
    let client = Handle::open_isolated(
        Open::Join {
            selection: selection.clone(),
            name: b"AuthPlayer".to_vec(),
            token: 1,
            release: Release::V1_4,
        }
        .with_password(secret.as_bytes()),
        None,
    )
    .unwrap();
    let client_view = wait_lobby(&client);
    assert_eq!(client_view.role(), JoinRole::Player);
    let mut creds = None;
    until(
        "authenticated player receives reconnect credentials",
        || {
            let _ = host.poll();
            let _ = client.poll();
            creds = client.reconnect_credentials();
            creds.is_some()
        },
    );
    let creds = creds.unwrap();

    // 7. Correct password spectator joins the open lobby cleanly.
    let spec_lobby = Handle::open_isolated(
        Open::Spectate {
            address: addr,
            name: b"LobbyWatcher".to_vec(),
            release: Release::V1_4,
        }
        .with_password(secret.as_bytes()),
        None,
    )
    .unwrap();
    let spec_view = wait_lobby(&spec_lobby);
    assert_eq!(spec_view.role(), JoinRole::Spectator);

    // 8. Start the match, then verify:
    //    (a) mid-game spectator with wrong password -> WrongPassword
    //    (b) mid-game spectator with right password -> admitted
    //    (c) disconnected player reconnecting with ReconnectCredentials bypasses password cleanly!
    client.action(Action::Ready).unwrap();
    until(
        "host sees AuthPlayer ready",
        || matches!(host.poll(), Some(Update::Lobby(v)) if v.snapshot.start_enabled()),
    );
    host.start_with_name(None).unwrap();
    let _host_ticket = wait_prepare(&host);
    let content = test_content();
    host.prepared(Ok(content)).unwrap();
    let _client_ticket = wait_prepare(&client);
    client.prepared(Ok(content)).unwrap();
    wait_validated(&host);
    wait_validated(&client);
    let host_binding = host.bind_world(1).unwrap();
    let _client_binding = client.bind_world(2).unwrap();

    // Drain initial SnapshotNeeded for spec_lobby.
    until("host emits SnapshotNeeded for lobby spectator", || {
        matches!(
            host.poll_gameplay(),
            Some(Gameplay::SnapshotNeeded { binding, connection })
                if binding == host_binding && connection.is_spectator()
        )
    });

    // Mid-game spectator with wrong password -> WrongPassword.
    let mid_bad_spec = Handle::open_isolated(
        Open::Spectate {
            address: addr,
            name: b"MidBad".to_vec(),
            release: Release::V1_4,
        }
        .with_password(b"nope"),
        None,
    )
    .unwrap();
    assert_eq!(wait_rejected(&mid_bad_spec), RejectReason::WrongPassword);

    // Mid-game spectator with correct password -> admitted (host sees SnapshotNeeded).
    let mid_good_spec = Handle::open_isolated(
        Open::Spectate {
            address: addr,
            name: b"MidGood".to_vec(),
            release: Release::V1_4,
        }
        .with_password(secret.as_bytes()),
        None,
    )
    .unwrap();
    until("host admits passworded mid-game spectator", || {
        matches!(
            host.poll_gameplay(),
            Some(Gameplay::SnapshotNeeded { binding, connection })
                if binding == host_binding && connection.is_spectator()
        )
    });

    // Drop the player and reconnect using ReconnectCredentials (no password supplied!):
    // reconnect token honors the authenticated session directly.
    drop(client);
    until("host observes player disconnect", || {
        matches!(
            host.poll_gameplay(),
            Some(Gameplay::Lost { binding, connection })
                if binding == host_binding && connection.slot() == creds.slot
        )
    });
    let reconnected = Handle::open_isolated(Open::Reconnect(creds.clone()), None).unwrap();
    until(
        "host admits reconnecting player via token without password",
        || {
            matches!(
                host.poll_gameplay(),
                Some(Gameplay::SnapshotNeeded { binding, connection })
                    if binding == host_binding && !connection.is_spectator() && connection.slot() == creds.slot
            )
        },
    );
    drop(reconnected);
    drop(mid_good_spec);
    drop(spec_lobby);
    drop(host);
}

/// The production host's grace, run through the 5 Hz maintenance passes a real
/// host makes while a player is away: the seat must still be theirs at the end
/// of the grace minus one tick, and only then become due for elimination.
#[test]
fn a_lost_seat_survives_maintenance_passes_for_the_production_grace_and_then_goes() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();

    let (host, _address, _frozen, client, client_slot, _creds) = start_two_human_session();
    let hb = host.bind_world(1).unwrap();
    let _cb = client.bind_world(2).unwrap();
    let mut adapter = Adapter::new(hb, true, 0, vec![Some(0), Some(client_slot)]).unwrap();
    adapter.hold_seats_for_reconnect();
    let mut session = TestSession::new(&image, &board);

    const LOST_AT: u32 = 100;
    drop(client);
    until("host observes the player's connection end", || {
        adapter
            .pump(
                &host,
                LOST_AT,
                &mut session.queue,
                &mut session.world.city.categories,
                Targets::default(),
                &mut session.world.city.pause,
                &mut session.tasks,
            )
            .unwrap();
        adapter.connection_ended(1)
    });

    let mut maintenance_passes = 0;
    for tick in (LOST_AT..LOST_AT + RECONNECT_GRACE_TICKS).step_by(5) {
        adapter
            .pump(
                &host,
                tick,
                &mut session.queue,
                &mut session.world.city.categories,
                Targets::default(),
                &mut session.world.city.pause,
                &mut session.tasks,
            )
            .unwrap();
        adapter
            .remove_departed(
                &host,
                &session.roster.manager.players,
                &mut session.queue,
                &mut session.world.city.categories,
                tick,
            )
            .unwrap();
        maintenance_passes += 1;
        assert_eq!(
            session.roster.manager.players[1].bytes[0x10], 1,
            "the seat was given up at tick {tick}"
        );
        assert!(!adapter.has_due_departures(tick), "tick {tick}");
        assert!(adapter.pending_departure.is_none(), "tick {tick}");
    }
    assert!(maintenance_passes >= 300, "{maintenance_passes}");
    assert_eq!(adapter.departed_tick[1], Some(LOST_AT));
    // Out of grace, the seat is due for the ordinary elimination.
    assert!(adapter.has_due_departures(LOST_AT + RECONNECT_GRACE_TICKS));
    drop(host);
}

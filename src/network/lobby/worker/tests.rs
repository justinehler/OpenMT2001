use super::*;
use crate::network::lobby::{
    Settings,
    tests::{names, settings},
};
// This bound catches hangs without imposing production response times on CI.
const WAIT: Duration = Duration::from_secs(60);

fn spawn_worker(owner: &'static Owner, open: Open) -> Result<Handle, String> {
    Handle::spawn_with_timeout(owner, open, WAIT, None)
}
fn owner() -> &'static Owner {
    Box::leak(Box::new(Owner::new().unwrap()))
}
/// A listening host with only its own row seated, and its address.
pub(super) fn open_lobby() -> (Handle, std::net::SocketAddr) {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let Update::Lobby(view) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    (host, view.address)
}
pub(crate) fn captured_owner(handle: &Handle) -> &'static Owner {
    handle.owner
}
pub(crate) fn gameplay_capacity(handle: &mut Handle, capacity: usize) -> usize {
    handle.gameplay_commands.set_capacity(capacity)
}
pub(crate) fn transport_closed(owner: &Owner) -> bool {
    owner.lock().unwrap().transport.is_none()
}
pub(super) fn wait(handle: &Handle, mut accept: impl FnMut(&Update) -> bool) -> Update {
    let deadline = Instant::now() + WAIT;
    loop {
        let update = handle
            .updates
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("worker result timed out or channel closed");
        if accept(&update) {
            return update;
        }
        if let Update::Failed(error) = update {
            panic!("{error}");
        }
    }
}
/// Leave gameplay unconsumed at the receiver, but prove every prior queued
/// send arrived. Chat uses a separate worker queue and can overtake gameplay.
pub(crate) fn gameplay_fence(sender: &Handle, binding: network::SessionBinding, receiver: &Handle) {
    let (done, flushed) = mpsc::channel();
    sender
        .gameplay_commands
        .send(Command::FlushGameplay(done))
        .unwrap();
    flushed.recv_timeout(WAIT).expect("gameplay sends stalled");
    // Synchronization sends enter the reliable transport directly. Only send
    // the marker once the worker has queued the entire gameplay prefix there.
    let marker = Message::Barrier {
        sender: 0,
        complete: 0,
    };
    let peer = receiver.chat_view().unwrap().local_peer;
    assert!(
        sender
            .send_synchronization(binding, Some(peer), marker.clone())
            .unwrap()
    );
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(ingress) = receiver.poll_synchronization() {
            assert_eq!(ingress.message, marker);
            return;
        }
        receiver.validate().unwrap();
        assert!(Instant::now() < deadline, "gameplay prefix did not arrive");
        thread::sleep(Duration::from_millis(2));
    }
}
fn host_open(settings: Settings) -> Open {
    Open::Host {
        address: "127.0.0.1:0".parse().unwrap(),
        snapshot: Snapshot::host(settings, b"Host".to_vec(), 0).unwrap(),
        token_names: names(),
    }
}
// A real TCP relay can hold every host reply after admission while requests
// continue flowing. Chat is an ordered fence: seeing it at the host proves the
// preceding actions arrived without relying on thread scheduling or sleeps.
struct DelayedReplies {
    address: SocketAddr,
    held: std::sync::Arc<AtomicBool>,
    requests_held: std::sync::Arc<AtomicBool>,
    stop: std::sync::Arc<AtomicBool>,
    relay: Option<thread::JoinHandle<()>>,
}
impl DelayedReplies {
    fn new(host: SocketAddr) -> Self {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let held = std::sync::Arc::new(AtomicBool::new(false));
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let requests_held = std::sync::Arc::new(AtomicBool::new(false));
        let requests_paused = requests_held.clone();
        let paused = held.clone();
        let stopped = stop.clone();
        listener.set_nonblocking(true).unwrap();
        let relay = thread::spawn(move || {
            let mut client = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
                    Err(e) => panic!("{e}"),
                }
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                thread::sleep(Duration::from_millis(1));
            };
            let mut server = std::net::TcpStream::connect(host).unwrap();
            client.set_nonblocking(true).unwrap();
            server.set_nonblocking(true).unwrap();
            let mut to_host = Vec::new();
            let mut to_client = Vec::new();
            let mut bytes = [0; 4096];
            while !stopped.load(Ordering::Relaxed) {
                for (source, buffer) in [(&mut client, &mut to_host), (&mut server, &mut to_client)]
                {
                    match source.read(&mut bytes) {
                        Ok(0) => return,
                        Ok(n) => buffer.extend_from_slice(&bytes[..n]),
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
                        Err(_) => return,
                    }
                }
                for (target, buffer, enabled) in [
                    (
                        &mut server,
                        &mut to_host,
                        !requests_paused.load(Ordering::Relaxed),
                    ),
                    (&mut client, &mut to_client, !paused.load(Ordering::Relaxed)),
                ] {
                    if enabled && !buffer.is_empty() {
                        match target.write(buffer) {
                            Ok(n) => {
                                buffer.drain(..n);
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
                            Err(_) => return,
                        }
                    }
                }
                thread::sleep(Duration::from_millis(1));
            }
        });
        Self {
            address,
            held,
            requests_held,
            stop,
            relay: Some(relay),
        }
    }
}
impl Drop for DelayedReplies {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(relay) = self.relay.take() {
            relay.join().unwrap();
        }
    }
}
fn delayed_client(host: &Handle, token: i8) -> (DelayedReplies, Handle, View) {
    let Update::Lobby(view) = wait(host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let probe = spawn_worker(owner(), Open::Probe(view.address)).unwrap();
    let Update::Probed(mut selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
        panic!()
    };
    drop(probe);
    let relay = DelayedReplies::new(view.address);
    selection.address = relay.address;
    let client = spawn_worker(
        owner(),
        Open::Join {
            selection,
            name: b"Client".to_vec(),
            token,
            release: crate::executable::release::Release::V1_4,
        },
    )
    .unwrap();
    let Update::Lobby(view) = wait(&client, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    relay.held.store(true, Ordering::Relaxed);
    (relay, client, view)
}
fn lobby_revision(handle: &Handle, revision: u64) -> View {
    let Update::Lobby(view) = wait(
        handle,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.revision >= revision),
    ) else {
        panic!()
    };
    view
}
#[test]
fn rapid_client_actions_survive_delayed_replies() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let (relay, client, initial) = delayed_client(&host, 1);
    let row = initial.snapshot.local_row(initial.local_peer).unwrap();
    let right = Action::Character { row, direction: 1 };
    let left = Action::Character { row, direction: -1 };
    let mut revision = initial.snapshot.revision;
    for (index, (actions, token, ready)) in [
        (vec![right, right, right], 4, false),
        (vec![left, right], 4, false),
        (vec![Action::Ready, Action::Ready], 4, false),
        (vec![right, Action::Ready], 5, true),
        (vec![Action::Ready, left], 4, false),
    ]
    .into_iter()
    .enumerate()
    {
        relay.held.store(true, Ordering::Relaxed);
        revision += actions.len() as u64;
        for action in actions {
            client.action(action).unwrap();
        }
        assert!(
            client
                .submit_chat(format!("batch {index}").into_bytes(), None)
                .unwrap()
        );
        chat_lines(&host, index + 1);
        relay.held.store(false, Ordering::Relaxed);
        let view = lobby_revision(&client, revision);
        assert_eq!(view.snapshot.revision, revision);
        assert_eq!(view.snapshot.rows[row].player.token, token);
        assert_eq!(view.snapshot.rows[row].player.ready, ready);
        assert_eq!(view.snapshot.settings, initial.snapshot.settings);
    }
}
#[test]
fn rapid_host_actions_use_current_rows_before_publication() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let (relay, client, initial) = delayed_client(&host, 1);
    let mut expected = initial.snapshot.clone();
    let actions = [
        Action::Character {
            row: 0,
            direction: 1,
        },
        Action::Character {
            row: 0,
            direction: 1,
        },
        Action::Character {
            row: 0,
            direction: -1,
        },
        Action::Kind(2),
        Action::Difficulty(2),
        Action::Difficulty(2),
        Action::Difficulty(2),
        Action::Difficulty(2),
        Action::Character {
            row: 2,
            direction: 1,
        },
        Action::Character {
            row: 2,
            direction: 1,
        },
        Action::Kind(3),
        Action::Kind(3),
        Action::Kind(3),
        Action::Ready,
        Action::Ready,
    ];
    for action in actions {
        expected.action(action, &names()).unwrap();
        host.action(action).unwrap();
    }
    let actual = lobby_revision(&host, expected.revision);
    assert_eq!(actual.snapshot.rows[0].player.token, 2);
    assert_eq!(actual.snapshot.rows[2].player.token, 4);
    assert_eq!(actual.snapshot.rows[2].difficulty, 1);
    assert_eq!(actual.snapshot.rows[3].player.kind, network::RowKind::Open);
    assert_eq!(actual.snapshot.settings, initial.snapshot.settings);
    assert_eq!(actual.snapshot, expected);
    relay.held.store(false, Ordering::Relaxed);
    assert_eq!(
        lobby_revision(&client, expected.revision).snapshot,
        expected
    );
}
#[test]
fn rapid_two_client_steps_resolve_competing_tokens_in_order() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let (first_relay, first, _) = delayed_client(&host, 1);
    let (second_relay, second, second_view) = delayed_client(&host, 2);
    // Both clients know both occupied tokens before replies are withheld.
    // Their first right steps would otherwise both choose free token 3.
    first_relay.held.store(false, Ordering::Relaxed);
    let first_view = lobby_revision(&first, second_view.snapshot.revision);
    first_relay.held.store(true, Ordering::Relaxed);
    let first_row = first_view
        .snapshot
        .local_row(first_view.local_peer)
        .unwrap();
    let second_row = second_view
        .snapshot
        .local_row(second_view.local_peer)
        .unwrap();
    let mut expected = second_view.snapshot.clone();
    for (index, (client, peer, row)) in [
        (&first, first_view.local_peer, first_row),
        (&second, second_view.local_peer, second_row),
        (&first, first_view.local_peer, first_row),
        (&second, second_view.local_peer, second_row),
    ]
    .into_iter()
    .enumerate()
    {
        let action = Action::Character { row, direction: 1 };
        expected
            .request(peer, expected.client_edit(peer, action).unwrap())
            .unwrap();
        client.action(action).unwrap();
        assert!(
            client
                .submit_chat(format!("step {index}").into_bytes(), None)
                .unwrap()
        );
        chat_lines(&host, index + 1);
        // The chat fence must leave this roster publication available, and
        // every competing step must resolve against the preceding result.
        assert_eq!(lobby_revision(&host, expected.revision).snapshot, expected);
    }
    assert_eq!(expected.rows[first_row].player.token, 5);
    assert_eq!(expected.rows[second_row].player.token, 6);
    first_relay.held.store(false, Ordering::Relaxed);
    second_relay.held.store(false, Ordering::Relaxed);
    assert_eq!(lobby_revision(&first, expected.revision).snapshot, expected);
    assert_eq!(
        lobby_revision(&second, expected.revision).snapshot,
        expected
    );
}
// A request and the chat line behind it can reach the host in separate worker
// passes, so the host may publish the new roster while a test still waits for chat.
#[test]
fn waiting_for_chat_leaves_lobby_updates_for_the_caller() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let (relay, client, initial) = delayed_client(&host, 1);
    let revision = initial.snapshot.revision;
    // Consume the join, leaving only the update caused by the step below.
    lobby_revision(&host, revision);
    let row = initial.snapshot.local_row(initial.local_peer).unwrap();
    client
        .action(Action::Character { row, direction: 1 })
        .unwrap();
    let deadline = Instant::now() + WAIT;
    while host.chat_view().unwrap().snapshot.revision == revision {
        assert!(Instant::now() < deadline, "host did not apply the step");
        thread::sleep(Duration::from_millis(1));
    }
    // Hold the line back long enough that the chat wait runs while only the
    // roster update is ready.
    relay.requests_held.store(true, Ordering::Relaxed);
    assert!(client.submit_chat(b"after".to_vec(), None).unwrap());
    let requests_held = relay.requests_held.clone();
    let release = thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        requests_held.store(false, Ordering::Relaxed);
    });
    chat_lines(&host, 1);
    release.join().unwrap();
    // Check before waiting: a consumed update would otherwise only time out.
    let Some(Update::Lobby(view)) = host.poll() else {
        panic!("the chat wait consumed the roster update");
    };
    assert_eq!(view.snapshot.revision, revision + 1);
}
#[test]
fn in_flight_client_step_uses_host_changes_and_preserves_row_ownership() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let (relay, client, initial) = delayed_client(&host, 1);
    let row = initial.snapshot.local_row(initial.local_peer).unwrap();
    relay.requests_held.store(true, Ordering::Relaxed);
    client
        .action(Action::Character { row, direction: 1 })
        .unwrap();
    assert!(
        client
            .submit_chat(b"step in flight".to_vec(), None)
            .unwrap()
    );
    chat_lines(&client, 1);
    // The host cannot edit the in-flight action's human row.
    host.action(Action::Character { row, direction: 1 })
        .unwrap();
    wait(&host, |u| matches!(u, Update::Notice(_)));
    host.action(Action::Character {
        row: 0,
        direction: 1,
    })
    .unwrap();
    let changed = lobby_revision(&host, initial.snapshot.revision + 1);
    assert_eq!(changed.snapshot.rows[0].player.token, 2);
    relay.requests_held.store(false, Ordering::Relaxed);
    chat_lines(&host, 1);
    relay.held.store(false, Ordering::Relaxed);
    let view = lobby_revision(&client, initial.snapshot.revision + 2);
    assert_eq!(view.snapshot.rows[0].player.token, 2);
    assert_eq!(view.snapshot.rows[row].player.token, 3);
    assert!(!view.snapshot.rows[row].player.ready);
    client
        .action(Action::Character {
            row: 0,
            direction: 1,
        })
        .unwrap();
    wait(&client, |u| matches!(u, Update::Notice(_)));
    client
        .action(Action::Character { row, direction: 1 })
        .unwrap();
    assert_eq!(
        lobby_revision(&client, initial.snapshot.revision + 3)
            .snapshot
            .rows[row]
            .player
            .token,
        4
    );
}
#[test]
fn in_flight_ready_edit_cannot_change_frozen_start_or_hide_prepare() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let (relay, client, initial) = delayed_client(&host, 1);
    client.action(Action::Ready).unwrap();
    assert!(client.submit_chat(b"ready".to_vec(), None).unwrap());
    chat_lines(&host, 1);
    relay.held.store(false, Ordering::Relaxed);
    let ready = lobby_revision(&client, initial.snapshot.revision + 1);
    assert!(ready.snapshot.start_enabled());
    relay.held.store(true, Ordering::Relaxed);
    relay.requests_held.store(true, Ordering::Relaxed);
    client.rename(b"name in flight".to_vec()).unwrap();
    client.action(Action::Ready).unwrap();
    assert!(
        client
            .submit_chat(b"unready in flight".to_vec(), None)
            .unwrap()
    );
    chat_lines(&client, 2);
    host.action(Action::Start).unwrap();
    let Update::Prepare(ticket) = wait(&host, |u| matches!(u, Update::Prepare(_))) else {
        panic!()
    };
    assert_eq!(ticket.view.snapshot, ready.snapshot);
    let content = network::Content {
        level: ready.snapshot.settings.level,
        parameter_bits: ready.snapshot.settings.parameter_bits,
        difficulty: ready.snapshot.settings.difficulty,
        map_checksum: 0,
        fingerprint: [4; 32],
    };
    host.prepared(Ok(content)).unwrap();
    // The host's Prepared command precedes this chat fence, so the launch
    // publication and Start are queued before the late edit's denial.
    assert!(host.submit_chat(b"start sent".to_vec(), None).unwrap());
    chat_lines(&host, 2);
    relay.requests_held.store(false, Ordering::Relaxed);
    chat_lines(&host, 3);
    relay.held.store(false, Ordering::Relaxed);
    let Update::Prepare(client_ticket) = wait(&client, |u| matches!(u, Update::Prepare(_))) else {
        panic!()
    };
    assert_eq!(client_ticket.view.snapshot, ready.snapshot);
    client.prepared(Ok(content)).unwrap();
    wait(&host, |u| matches!(u, Update::Validated));
    wait(&client, |u| matches!(u, Update::Validated));
}
#[test]
fn loopback_probe_join_edit_revision_start_and_leave_over_real_transport() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let probe = spawn_worker(owner(), Open::Probe(initial.address)).unwrap();
    let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
        panic!()
    };
    assert_eq!(selection.snapshot.settings, settings());
    assert_eq!(selection.snapshot.capacity(), (1, 6));
    drop(probe);
    let join = spawn_worker(
        owner(),
        Open::Join {
            selection,
            name: b"Client".to_vec(),
            token: 3,
            release: crate::executable::release::Release::V1_4,
        },
    )
    .unwrap();
    let Update::Lobby(client) = wait(&join, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    assert!(!client.host);
    assert_eq!(
        client.snapshot.rows[client.snapshot.local_row(client.local_peer).unwrap()]
            .player
            .name,
        b"Client"
    );
    let revision = client.snapshot.revision;
    assert!(!client.snapshot.start_enabled());
    join.action(Action::Ready).unwrap();
    let Update::Lobby(ready) = wait(
        &join,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.revision > revision),
    ) else {
        panic!()
    };
    assert!(ready.snapshot.start_enabled());
    wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.revision == ready.snapshot.revision),
    );
    host.action(Action::Start).unwrap();
    let Update::Prepare(ticket) = wait(&host, |u| matches!(u, Update::Prepare(_))) else {
        panic!()
    };
    assert_eq!(ticket.view.snapshot, ready.snapshot);
    let content = network::Content {
        level: ticket.view.snapshot.settings.level,
        parameter_bits: ticket.view.snapshot.settings.parameter_bits,
        difficulty: ticket.view.snapshot.settings.difficulty,
        map_checksum: 0,
        fingerprint: [4; 32],
    };
    host.prepared(Ok(content)).unwrap();
    let Update::Prepare(client_ticket) = wait(&join, |u| matches!(u, Update::Prepare(_))) else {
        panic!()
    };
    assert_eq!(client_ticket.seed, ticket.seed);
    assert_eq!(client_ticket.expected, Some(content));
    assert_eq!(client_ticket.view.snapshot, ticket.view.snapshot);
    assert_eq!(host.owner.phase(), Ok(network::Phase::Lobby));
    join.prepared(Ok(content)).unwrap();
    wait(&host, |u| matches!(u, Update::Validated));
    wait(&join, |u| matches!(u, Update::Validated));
    assert_eq!(host.owner.phase(), Ok(network::Phase::Starting));
    let binding = host.bind_world(10).unwrap();
    let other = join.bind_world(11).unwrap();
    assert_eq!(host.validate_binding(binding), Ok(()));
    assert_eq!(join.validate_binding(other), Ok(()));
    drop(join);
    drop(host);
}
#[test]
fn stale_worker_retirement_cannot_close_replacement() {
    let owner = owner();
    let old = spawn_worker(owner, host_open(settings())).unwrap();
    wait(&old, |u| matches!(u, Update::Lobby(_)));
    let attempt = old.attempt;
    drop(old);
    let next = spawn_worker(owner, host_open(settings())).unwrap();
    wait(&next, |u| matches!(u, Update::Lobby(_)));
    assert_eq!(owner.retire(attempt), Err(network::Error::StaleAttempt));
    assert_eq!(owner.phase(), Ok(network::Phase::Lobby));
}
#[test]
fn blocking_connect_is_structurally_inside_worker_and_poll_is_nonblocking() {
    let source: String = include_str!("../worker.rs")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let spawn = source.find(".spawn(move||").unwrap();
    let run_call = source[spawn..].find("run(owner,attempt").unwrap() + spawn;
    let run_fn = source.find("fnrun(").unwrap();
    let connect = source.find("owner.connect(").unwrap();
    assert!(spawn < run_call && run_call < run_fn && run_fn < connect);
    assert_eq!(source.matches("owner.connect(").count(), 1);
    let owner = owner();
    let handle = spawn_worker(owner, Open::Probe("127.0.0.1:1".parse().unwrap())).unwrap();
    let start = Instant::now();
    for _ in 0..100 {
        let _ = handle.poll();
    }
    assert!(start.elapsed() < Duration::from_millis(100));
}

#[test]
fn full_six_human_session_still_answers_read_only_probes() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let mut clients = Vec::new();
    for i in 1..6 {
        let probe = spawn_worker(owner(), Open::Probe(initial.address)).unwrap();
        let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
            panic!()
        };
        drop(probe);
        let join = spawn_worker(
            owner(),
            Open::Join {
                selection,
                name: format!("Client {i}").into_bytes(),
                token: i,
                release: crate::executable::release::Release::V1_4,
            },
        )
        .unwrap();
        wait(&join, |u| matches!(u, Update::Lobby(_)));
        clients.push(join);
    }
    let probe = spawn_worker(owner(), Open::Probe(initial.address)).unwrap();
    let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
        panic!()
    };
    assert_eq!(selection.snapshot.capacity(), (6, 6));
    assert_eq!(clients.len(), 5);
}

#[test]
fn join_refuses_a_rehosted_session_selected_by_an_earlier_probe() {
    let host_owner = owner();
    let host = spawn_worker(host_owner, host_open(settings())).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let probe = spawn_worker(owner(), Open::Probe(initial.address)).unwrap();
    let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
        panic!()
    };
    drop(probe);
    drop(host);
    let replacement = spawn_worker(
        host_owner,
        Open::Host {
            address: initial.address,
            snapshot: Snapshot::host(settings(), b"Host".to_vec(), 0).unwrap(),
            token_names: names(),
        },
    )
    .unwrap();
    wait(&replacement, |u| matches!(u, Update::Lobby(_)));
    let join = spawn_worker(
        owner(),
        Open::Join {
            selection,
            name: b"Client".to_vec(),
            token: 1,
            release: crate::executable::release::Release::V1_4,
        },
    )
    .unwrap();
    let Update::Failed(message) = wait(&join, |u| matches!(u, Update::Failed(_))) else {
        panic!()
    };
    assert!(message.contains("selected session changed"));
    assert_eq!(host_owner.phase(), Ok(network::Phase::Lobby));
}

#[test]
fn cancelling_an_unjoined_connection_keeps_existing_lobby_peers() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let probe = spawn_worker(owner(), Open::Probe(initial.address)).unwrap();
    let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
        panic!()
    };
    drop(probe);
    let client = spawn_worker(
        owner(),
        Open::Join {
            selection,
            name: b"Client".to_vec(),
            token: 1,
            release: crate::executable::release::Release::V1_4,
        },
    )
    .unwrap();
    let Update::Lobby(joined) = wait(&client, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let extra = Owner::new().unwrap();
    let attempt = extra.begin().unwrap();
    extra.connect(attempt, initial.address, WAIT).unwrap();
    let deadline = Instant::now() + WAIT;
    while extra.phase().unwrap() != network::Phase::Lobby {
        extra.pump(attempt, None).unwrap();
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    extra.retire(attempt).unwrap();
    host.action(Action::Ready).unwrap();
    let Update::Lobby(next) = wait(
        &client,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.revision > joined.snapshot.revision),
    ) else {
        panic!()
    };
    assert_eq!(next.snapshot.capacity().0, 2);
    assert_eq!(next.snapshot.revision, joined.snapshot.revision + 1);
}

#[test]
fn mismatched_content_leaves_only_the_mismatching_player_out_of_the_start() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let probe = spawn_worker(owner(), Open::Probe(initial.address)).unwrap();
    let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
        panic!()
    };
    drop(probe);
    let join = spawn_worker(
        owner(),
        Open::Join {
            selection,
            name: b"Other".to_vec(),
            token: 2,
            release: crate::executable::release::Release::V1_4,
        },
    )
    .unwrap();
    wait(&join, |u| matches!(u, Update::Lobby(_)));
    join.action(Action::Ready).unwrap();
    wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.start_enabled()),
    );
    host.action(Action::Start).unwrap();
    let Update::Prepare(ticket) = wait(&host, |u| matches!(u, Update::Prepare(_))) else {
        panic!()
    };
    let mut content = network::Content {
        level: ticket.view.snapshot.settings.level,
        parameter_bits: ticket.view.snapshot.settings.parameter_bits,
        difficulty: ticket.view.snapshot.settings.difficulty,
        map_checksum: 0,
        fingerprint: [3; 32],
    };
    host.prepared(Ok(content)).unwrap();
    wait(&join, |u| matches!(u, Update::Prepare(_)));
    content.fingerprint[0] ^= 1;
    join.prepared(Ok(content)).unwrap();
    let Update::Failed(error) = wait(&join, |u| matches!(u, Update::Failed(_))) else {
        panic!()
    };
    assert!(error.contains("digest mismatch"));
    // The host is told who was left out and starts without them: one
    // player's different game files do not end the host's start.
    let Update::Notice(notice) = wait(&host, |u| matches!(u, Update::Notice(_))) else {
        panic!()
    };
    assert!(
        notice.contains("Other") && notice.contains("game files"),
        "{notice}"
    );
    wait(&host, |u| matches!(u, Update::Validated));
    assert!(host.failure.lock().unwrap().is_none());
    // The mismatching player never constructs; the host's own world is released.
    assert!(join.bind_world(2).is_err());
    let binding = host.bind_world(1).unwrap();
    wait_startup_loss(&host, binding, 1);
}

#[test]
fn cancelling_content_staging_cannot_release_or_retire_a_replacement() {
    let owner = owner();
    let old = spawn_worker(owner, host_open(settings())).unwrap();
    wait(&old, |u| matches!(u, Update::Lobby(_)));
    old.action(Action::Kind(1)).unwrap();
    wait(
        &old,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.start_enabled()),
    );
    old.action(Action::Start).unwrap();
    let Update::Prepare(ticket) = wait(&old, |u| matches!(u, Update::Prepare(_))) else {
        panic!()
    };
    let (entered, staged) = mpsc::sync_channel(1);
    let (release, resume) = mpsc::sync_channel(1);
    let ui_thread = thread::current().id();
    old.stage(move || {
        assert_ne!(thread::current().id(), ui_thread);
        entered.send(()).unwrap();
        resume.recv_timeout(WAIT).unwrap();
        Ok(network::Content {
            level: ticket.view.snapshot.settings.level,
            parameter_bits: ticket.view.snapshot.settings.parameter_bits,
            difficulty: ticket.view.snapshot.settings.difficulty,
            map_checksum: 0,
            fingerprint: [8; 32],
        })
    })
    .unwrap();
    staged.recv_timeout(WAIT).unwrap();
    old.cancellation().cancel();
    assert!(old.validate().is_err());
    let next = spawn_worker(owner, host_open(settings())).unwrap();
    wait(&next, |u| matches!(u, Update::Lobby(_)));
    release.send(()).unwrap();
    drop(old);
    assert_eq!(owner.phase(), Ok(network::Phase::Lobby));
    assert!(next.validate().is_ok());
}

#[cfg(feature = "lua4")]
pub(crate) fn playing_pair(with_ai: bool) -> (Handle, Handle, u8) {
    let host_owner = owner();
    let client_owner = owner();
    let mut open = host_open(settings());
    if let Open::Host { snapshot, .. } = &mut open
        && with_ai
    {
        snapshot.action(Action::Kind(2), &names()).unwrap();
    }
    let host = spawn_worker(host_owner, open).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let probe = spawn_worker(owner(), Open::Probe(initial.address)).unwrap();
    let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
        panic!()
    };
    drop(probe);
    let client = spawn_worker(
        client_owner,
        Open::Join {
            selection,
            name: b"Client".to_vec(),
            token: if with_ai { 2 } else { 1 },
            release: crate::executable::release::Release::V1_4,
        },
    )
    .unwrap();
    let Update::Lobby(view) = wait(&client, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    client.action(Action::Ready).unwrap();
    wait(
        &host,
        |u| matches!(u,Update::Lobby(v) if v.snapshot.start_enabled()),
    );
    host.action(Action::Start).unwrap();
    let Update::Prepare(ticket) = wait(&host, |u| matches!(u, Update::Prepare(_))) else {
        panic!()
    };
    let content = network::Content {
        level: ticket.view.snapshot.settings.level,
        parameter_bits: ticket.view.snapshot.settings.parameter_bits,
        difficulty: ticket.view.snapshot.settings.difficulty,
        map_checksum: 0,
        fingerprint: [5; 32],
    };
    host.prepared(Ok(content)).unwrap();
    wait(&client, |u| matches!(u, Update::Prepare(_)));
    client.prepared(Ok(content)).unwrap();
    wait(&host, |u| matches!(u, Update::Validated));
    wait(&client, |u| matches!(u, Update::Validated));
    (host, client, view.local_peer)
}

#[cfg(feature = "lua4")]
#[test]
fn gameplay_fence_retains_requests_across_multiple_worker_batches() {
    use network::{
        Transfer,
        commands::{Gameplay, Request},
    };
    let (host, client, _) = playing_pair(false);
    host.bind_world(1).unwrap();
    let binding = client.bind_world(2).unwrap();
    // The worker takes at most 32 queued commands per pass. The marker must
    // follow all passes, while leaving the receiver's gameplay FIFO intact.
    for serial in 0..96 {
        client
            .send_gameplay(
                binding,
                None,
                Message::CommandRequest(Request::transfer(
                    serial,
                    Transfer {
                        category: 7,
                        owner: 2,
                        amount: 500,
                        due: 0,
                    },
                )),
            )
            .unwrap();
    }
    gameplay_fence(&client, binding, &host);
    for serial in 0..96 {
        let Some(Gameplay::Frame(ingress)) = host.poll_gameplay() else {
            panic!("request {serial} did not precede the fence");
        };
        let Message::CommandRequest(request) = ingress.message else {
            panic!("expected request {serial}");
        };
        assert_eq!(request.serial, serial);
    }
    assert!(host.poll_gameplay().is_none());
}

/// Pause after Start is sent, before any client reports its content ready.
fn preparing_peers(count: usize) -> (Handle, Vec<(Handle, u8)>, network::Content) {
    preparing_peers_with_buffers(count, false)
}

pub(super) fn preparing_peers_with_buffers(
    count: usize,
    small: bool,
) -> (Handle, Vec<(Handle, u8)>, network::Content) {
    preparing_peers_with(count, small, WAIT)
}

/// `client_timeout` also bounds how long a survivor waits for a successor.
fn preparing_peers_with(
    count: usize,
    small: bool,
    client_timeout: Duration,
) -> (Handle, Vec<(Handle, u8)>, network::Content) {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let mut clients = Vec::new();
    for token in 1..=count as i8 {
        let probe = spawn_worker(owner(), Open::Probe(initial.address)).unwrap();
        let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
            panic!()
        };
        drop(probe);
        let client_owner = owner();
        client_owner
            .small_socket_buffers
            .store(small, Ordering::Relaxed);
        let open = Open::Join {
            selection,
            name: format!("Client {token}").into_bytes(),
            token,
            release: crate::executable::release::Release::V1_4,
        };
        let client = Handle::spawn_with_timeout(client_owner, open, client_timeout, None).unwrap();
        let Update::Lobby(view) = wait(&client, |u| matches!(u, Update::Lobby(_))) else {
            panic!()
        };
        client.action(Action::Ready).unwrap();
        clients.push((client, view.local_peer));
    }
    wait(&host, |u| {
        matches!(u, Update::Lobby(v)
            if v.snapshot.capacity().0 == count + 1 && v.snapshot.start_enabled())
    });
    host.action(Action::Start).unwrap();
    let Update::Prepare(ticket) = wait(&host, |u| matches!(u, Update::Prepare(_))) else {
        panic!()
    };
    let content = network::Content {
        level: ticket.view.snapshot.settings.level,
        parameter_bits: ticket.view.snapshot.settings.parameter_bits,
        difficulty: ticket.view.snapshot.settings.difficulty,
        map_checksum: 0,
        fingerprint: [6; 32],
    };
    (host, clients, content)
}

fn starting_peers(count: usize) -> (Handle, Vec<(Handle, u8)>, network::Content) {
    start_peers(preparing_peers(count))
}

fn start_peers(
    (host, clients, content): (Handle, Vec<(Handle, u8)>, network::Content),
) -> (Handle, Vec<(Handle, u8)>, network::Content) {
    host.prepared(Ok(content)).unwrap();
    for (client, _) in &clients {
        wait(client, |u| matches!(u, Update::Prepare(_)));
    }
    (host, clients, content)
}

/// A started host with `count` joined human clients, each with its peer slot.
pub(crate) fn playing_peers(count: usize) -> (Handle, Vec<(Handle, u8)>) {
    validate_peers(starting_peers(count))
}

fn validate_peers(
    (host, clients, content): (Handle, Vec<(Handle, u8)>, network::Content),
) -> (Handle, Vec<(Handle, u8)>) {
    for (client, _) in &clients {
        client.prepared(Ok(content)).unwrap();
    }
    wait(&host, |u| matches!(u, Update::Validated));
    for (client, _) in &clients {
        wait(client, |u| matches!(u, Update::Validated));
    }
    (host, clients)
}

/// Retry nonblocking test-peer I/O without resetting its overall deadline.
fn standby_io<T>(end: Instant, operation: &str, mut io: impl FnMut() -> std::io::Result<T>) -> T {
    loop {
        assert!(Instant::now() < end, "standby {operation} timed out");
        match io() {
            Ok(value) => return value,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                ) =>
            {
                thread::sleep(Duration::from_millis(1));
            }
            Err(error) => panic!("standby {operation}: {error}"),
        }
    }
}

/// Replace one advertised standby address with a raw peer that reads Resume
/// and then either closes or sends an explicit rejection. The other peers keep
/// their real workers and the original admission ranks.
pub(crate) fn replace_standby_candidate(
    clients: &[&Handle],
    candidate: u8,
    reply: Option<Message>,
) -> thread::JoinHandle<()> {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let session = clients[0].owner.lock().unwrap().session.unwrap();
    for client in clients {
        let mut state = client.owner.lock().unwrap();
        state
            .directory
            .iter_mut()
            .find(|e| e.0 == candidate)
            .unwrap()
            .2 = address;
    }
    let mut expected: Vec<_> = clients
        .iter()
        .map(|client| client.chat_view().unwrap().local_peer)
        .collect();
    thread::spawn(move || {
        let end = Instant::now() + WAIT;
        while !expected.is_empty() {
            let (mut socket, _) = standby_io(end, "accept", || listener.accept());
            // Do not depend on whether accept inherits the listener's mode.
            // Preserve partial progress across WouldBlock, under one deadline
            // for all expected survivors rather than a timeout per syscall.
            socket.set_nonblocking(true).unwrap();
            let mut bytes = [0; network::codec::HEADER + 13];
            let mut filled = 0;
            while filled < bytes.len() {
                let count = standby_io(end, "read Resume", || socket.read(&mut bytes[filled..]));
                assert_ne!(count, 0, "standby closed before its complete Resume");
                filled += count;
            }
            let frame = network::codec::decode(&bytes).unwrap();
            assert_eq!(frame.session, session);
            assert_eq!(frame.sequence, 0);
            let Message::Resume { slot, .. } = frame.message else {
                panic!("expected standby Resume");
            };
            let index = expected
                .iter()
                .position(|&peer| peer == slot)
                .expect("unexpected or duplicate standby survivor");
            expected.swap_remove(index);
            if let Some(message) = &reply {
                let bytes = network::codec::encode(&network::Frame {
                    session,
                    sequence: 0,
                    message: message.clone(),
                })
                .unwrap();
                let mut written = 0;
                while written < bytes.len() {
                    let count =
                        standby_io(end, "write rejection", || socket.write(&bytes[written..]));
                    assert_ne!(count, 0, "standby stopped writing its rejection");
                    written += count;
                }
            }
        }
    })
}

#[test]
fn explicit_standby_rejection_ends_the_survivor_with_the_existing_error() {
    for ahead in [false, true] {
        let (host, mut clients) = playing_peers(2);
        let (survivor, _) = clients.pop().unwrap();
        let (candidate, candidate_slot) = clients.pop().unwrap();
        host.bind_world(1).unwrap();
        let binding = survivor.bind_world(2).unwrap();
        let responder = replace_standby_candidate(
            &[&survivor],
            candidate_slot,
            Some(Message::ResumeRejected { ahead }),
        );
        drop(candidate);
        drop(host);
        let Update::Failed(error) = wait(&survivor, |u| matches!(u, Update::Failed(_))) else {
            panic!("expected explicit resume rejection");
        };
        assert_eq!(error, migration::rejected(ahead));
        assert_eq!(survivor.validate_binding(binding), Err(error));
        responder.join().unwrap();
    }
}

/// Keep the admitted compact player order: the lost row is removed by the
/// same Gameplay::Lost path as a departure during play, never replaced by AI.
pub(crate) fn startup_departure(count: usize) -> (Handle, Vec<(Handle, u8)>, u8) {
    let (host, mut clients, content) = starting_peers(count);
    let (leaving, peer) = clients.pop().unwrap();
    drop(leaving);
    for (client, _) in &clients {
        client.prepared(Ok(content)).unwrap();
    }
    wait(&host, |u| matches!(u, Update::Validated));
    for (client, _) in &clients {
        wait(client, |u| matches!(u, Update::Validated));
    }
    (host, clients, peer)
}

fn wait_startup_loss(host: &Handle, binding: network::SessionBinding, peer: u8) {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(item) = host.poll_gameplay() {
            let network::commands::Gameplay::Lost {
                binding: seen,
                connection,
            } = item
            else {
                panic!("unexpected gameplay before startup departure");
            };
            assert_eq!(seen, binding);
            assert_eq!(connection.slot(), peer);
            break;
        }
        if let Some(Update::Failed(error)) = host.poll() {
            panic!("{error}");
        }
        assert!(
            Instant::now() < deadline,
            "startup departure was not retained"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

/// A seated, ready player whose process hangs with its connection open is
/// dropped at startup and the others start without it.
#[test]
fn startup_drops_a_silent_connected_peer_and_commits_the_others() {
    let (host, mut clients, content) = preparing_peers(2);
    let (silent, peer) = clients.pop().unwrap();
    host.owner.silence_limit(Duration::from_secs(5));
    // Holding its owner stops the worker from reading or writing.
    let frozen = silent.owner.lock().unwrap();
    host.prepared(Ok(content)).unwrap();
    for (client, _) in &clients {
        wait(client, |u| matches!(u, Update::Prepare(_)));
        client.prepared(Ok(content)).unwrap();
    }
    wait(&host, |u| matches!(u, Update::Validated));
    for (client, _) in &clients {
        wait(client, |u| matches!(u, Update::Validated));
        client.bind_world(2).unwrap();
    }
    let binding = host.bind_world(1).unwrap();
    wait_startup_loss(&host, binding, peer);
    assert!(!host.host_lost());
    drop(frozen);
}

/// The host is told which player stopped answering, so the screen can say why
/// that player is gone; a player who simply leaves is not recorded.
#[test]
fn a_dropped_silent_client_is_recorded_for_the_hosts_notice() {
    let (host, mut clients, content) = preparing_peers(2);
    let (silent, _) = clients.pop().unwrap();
    assert!(host.silent_peer().is_none());
    host.owner.silence_limit(Duration::from_secs(5));
    let frozen = silent.owner.lock().unwrap();
    host.prepared(Ok(content)).unwrap();
    for (client, _) in &clients {
        wait(client, |u| matches!(u, Update::Prepare(_)));
        client.prepared(Ok(content)).unwrap();
    }
    let deadline = Instant::now() + WAIT;
    let lost = loop {
        if let Some(lost) = host.silent_peer() {
            break lost;
        }
        assert!(
            Instant::now() < deadline,
            "the silent peer was not recorded"
        );
        thread::sleep(Duration::from_millis(20));
    };
    assert!(!lost.was_host);
    drop(frozen);
}

/// A client whose host stops answering records the host, by name.
#[test]
fn a_silent_host_is_recorded_for_the_clients_notice() {
    let (host, clients) = playing_peers(1);
    let (client, _) = &clients[0];
    client.owner.silence_limit(Duration::from_secs(4));
    host.bind_world(1).unwrap();
    client.bind_world(2).unwrap();
    let frozen = host.owner.lock().unwrap();
    let deadline = Instant::now() + WAIT;
    let lost = loop {
        if let Some(lost) = client.silent_peer() {
            break lost;
        }
        assert!(
            Instant::now() < deadline,
            "the silent host was not recorded"
        );
        thread::sleep(Duration::from_millis(20));
    };
    assert!(lost.was_host);
    assert_eq!(lost.name, b"Host");
    drop(frozen);
}

/// Before the full silence limit drops a frozen peer, the worker publishes a
/// waiting-for-peer notice that clears as soon as the peer answers again, or
/// gives way to the silence-drop notice if it stays frozen.
#[test]
fn a_silent_peer_reports_waiting_before_drop_and_clears_when_it_answers() {
    let (host, clients) = playing_peers(1);
    let (client, _) = &clients[0];
    client.owner.silence_notice_delay(Duration::from_secs(2));
    client.owner.silence_limit(Duration::from_secs(6));
    host.bind_world(1).unwrap();
    client.bind_world(2).unwrap();
    assert!(client.waiting_peer().is_none());

    // Freeze the host briefly past the waiting notice delay, then resume it.
    let frozen = host.owner.lock().unwrap();
    let deadline = Instant::now() + WAIT;
    let waiting = loop {
        if let Some(waiting) = client.waiting_peer() {
            break waiting;
        }
        assert!(
            Instant::now() < deadline,
            "waiting notice was not published for silent host"
        );
        thread::sleep(Duration::from_millis(20));
    };
    assert!(waiting.was_host);
    assert_eq!(waiting.name, b"Host");
    assert!(client.silent_peer().is_none());
    drop(frozen);

    let deadline = Instant::now() + WAIT;
    while client.waiting_peer().is_some() {
        assert!(
            Instant::now() < deadline,
            "waiting notice did not clear once host answered"
        );
        thread::sleep(Duration::from_millis(20));
    }
    assert!(client.silent_peer().is_none());

    // Freeze the host until the silence limit: waiting appears, then yields to silent_peer.
    let frozen = host.owner.lock().unwrap();
    let deadline = Instant::now() + WAIT;
    let lost = loop {
        if let Some(lost) = client.silent_peer() {
            break lost;
        }
        assert!(
            Instant::now() < deadline,
            "silent host was not dropped at silence limit"
        );
        thread::sleep(Duration::from_millis(20));
    };
    assert!(lost.was_host);
    assert_eq!(lost.name, b"Host");
    assert!(client.waiting_peer().is_none());
    drop(frozen);
}

#[test]
fn slow_content_staging_keeps_answering_the_other_players() {
    let (host, clients, content) = preparing_peers(1);
    let (client, peer) = &clients[0];
    host.prepared(Ok(content)).unwrap();
    wait(client, |u| matches!(u, Update::Prepare(_)));
    let (release, resume) = mpsc::sync_channel(1);
    client
        .stage(move || {
            resume.recv_timeout(WAIT).unwrap();
            Ok(content)
        })
        .unwrap();
    let end = Instant::now() + Duration::from_secs(4);
    while Instant::now() < end {
        let silence = host.owner.silence(*peer);
        assert!(silence < Duration::from_millis(2500), "{silence:?}");
        thread::sleep(Duration::from_millis(20));
    }
    release.send(()).unwrap();
    wait(&host, |u| matches!(u, Update::Validated));
    wait(client, |u| matches!(u, Update::Validated));
}

#[test]
fn a_silent_connected_peer_loses_its_lobby_row() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    // The relay now holds everything the host sends, so this player is deaf.
    let (_replies, _client, view) = delayed_client(&host, 1);
    assert_eq!(view.snapshot.capacity().0, 2);
    host.owner.silence_limit(Duration::from_secs(5));
    wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.capacity().0 == 1),
    );
}

/// The transport answers for the game: building the world, and then a game
/// nobody is polling (paused in a dialog or minimized), keep every place.
#[test]
fn loading_and_unpolled_games_are_not_dropped() {
    let (host, clients) = playing_peers(1);
    let (client, peer) = &clients[0];
    for handle in [&host, client] {
        handle.owner.silence_limit(Duration::from_secs(4));
    }
    thread::sleep(Duration::from_secs(6));
    host.bind_world(1).unwrap();
    client.bind_world(2).unwrap();
    thread::sleep(Duration::from_secs(6));
    assert!(host.owner.silence(*peer) < Duration::from_secs(3));
    assert!(client.owner.silence(0) < Duration::from_secs(3));
    while let Some(item) = host.poll_gameplay() {
        assert!(!matches!(item, network::commands::Gameplay::Lost { .. }));
    }
    assert!(!client.host_lost());
}

#[test]
fn startup_peer_loss_commits_host_and_remaining_client_and_retains_removal() {
    let (host, clients, peer) = startup_departure(2);
    assert_eq!(clients.len(), 1);
    clients[0].0.bind_world(2).unwrap();
    let binding = host.bind_world(1).unwrap();
    wait_startup_loss(&host, binding, peer);
    assert_eq!(host.validate_binding(binding), Ok(()));
    assert!(!host.host_lost());
}

#[test]
fn startup_directory_excludes_client_lost_before_ready_and_retains_removal() {
    let (host, clients, departed) = startup_departure(2);
    let [(client, own_slot)] = clients.as_slice() else {
        panic!("one client must survive");
    };
    // startup_departure has received Validated from both survivors: the
    // directory arrived before StartCommit even with a departed human row.
    assert_eq!(host.owner.phase(), Ok(network::Phase::Starting));
    assert_eq!(client.owner.phase(), Ok(network::Phase::Starting));
    let directory = host.owner.lock().unwrap().directory.clone();
    assert_eq!(directory.len(), 1);
    assert_eq!(directory[0].0, *own_slot);
    assert_eq!(client.owner.lock().unwrap().directory, directory);
    let frozen = host.chat_view().unwrap().snapshot;
    assert!(frozen.local_row(departed).is_some());
    assert_eq!(frozen.capacity().0, 3);
    assert!(host.poll_gameplay().is_none());
    client.bind_world(2).unwrap();
    let binding = host.bind_world(1).unwrap();
    wait_startup_loss(&host, binding, departed);
    assert_eq!(host.validate_binding(binding), Ok(()));
}

#[test]
fn startup_last_client_loss_commits_host_and_retains_removal() {
    let (host, clients, peer) = startup_departure(1);
    assert!(clients.is_empty());
    let binding = host.bind_world(1).unwrap();
    wait_startup_loss(&host, binding, peer);
    assert_eq!(host.validate_binding(binding), Ok(()));
    assert!(!host.host_lost());
}

#[test]
fn startup_last_client_loss_before_host_prepared_still_commits_and_retains_removal() {
    let (host, mut clients, content) = preparing_peers(1);
    let (leaving, peer) = clients.pop().unwrap();
    drop(leaving);
    let deadline = Instant::now() + WAIT;
    while host.owner.lock().unwrap().peers[peer as usize].is_some() {
        if let Some(Update::Failed(error)) = host.poll() {
            panic!("{error}");
        }
        assert!(Instant::now() < deadline, "connection end was not observed");
        thread::sleep(Duration::from_millis(5));
    }
    host.prepared(Ok(content)).unwrap();
    wait(&host, |u| matches!(u, Update::Validated));
    let binding = host.bind_world(1).unwrap();
    wait_startup_loss(&host, binding, peer);
    assert_eq!(host.validate_binding(binding), Ok(()));
}

/// 0x450670 before start: losing a client opens its row (kind 6 notice: empty
/// name, no character, no peer, open, not ready) and republishes the roster.
#[test]
fn lobby_peer_loss_reopens_its_row_for_the_remaining_peers() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let mut joined = Vec::new();
    for token in [1, 2] {
        let probe = spawn_worker(owner(), Open::Probe(initial.address)).unwrap();
        let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
            panic!()
        };
        drop(probe);
        let client = spawn_worker(
            owner(),
            Open::Join {
                selection,
                name: format!("Client {token}").into_bytes(),
                token,
                release: crate::executable::release::Release::V1_4,
            },
        )
        .unwrap();
        let Update::Lobby(view) = wait(&client, |u| matches!(u, Update::Lobby(_))) else {
            panic!()
        };
        joined.push((client, view.local_peer));
    }
    let Update::Lobby(full) = wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.capacity().0 == 3),
    ) else {
        panic!()
    };
    let (leaving, peer) = joined.remove(0);
    let row = full.snapshot.local_row(peer).unwrap();
    drop(leaving);
    let Update::Lobby(after) = wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.capacity().0 == 2),
    ) else {
        panic!()
    };
    let open = &after.snapshot.rows[row];
    assert_eq!(open.peer, None);
    assert_eq!(open.player.kind, network::RowKind::Open);
    assert_eq!((open.player.token, open.player.ready), (-1, false));
    assert!(open.player.name.is_empty());
    assert!(after.snapshot.revision > full.snapshot.revision);
    // The remaining client sees the same reopened row and stays admitted.
    let (remaining, _) = &joined[0];
    let Update::Lobby(seen) = wait(
        remaining,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.revision == after.snapshot.revision),
    ) else {
        panic!()
    };
    assert_eq!(seen.snapshot.rows[row], after.snapshot.rows[row]);
}

/// A barrier sent to a client whose link is closing is just not sent: every
/// call while the connection ends returns Ok, and the last ones return false.
#[cfg(feature = "lua4")]
#[test]
fn synchronization_to_a_departing_client_is_never_an_error() {
    let (host, client, peer) = playing_pair(false);
    let binding = host.bind_world(1).unwrap();
    client.bind_world(2).unwrap();
    drop(client);
    let barrier = Message::Barrier {
        sender: 0,
        complete: 0,
    };
    let deadline = Instant::now() + WAIT;
    loop {
        match host.send_synchronization(binding, Some(peer), barrier.clone()) {
            Ok(true) => (),
            Ok(false) => break,
            Err(error) => panic!("send to a departing client failed: {error}"),
        }
        assert!(Instant::now() < deadline, "connection end was not observed");
        thread::sleep(Duration::from_micros(200));
    }
}

/// Both playing survivors retain their transport and receive the ordered handoff.
#[cfg(feature = "lua4")]
#[test]
fn playing_client_that_loses_the_host_resumes_without_failure() {
    let (host, mut clients) = playing_peers(2);
    let (client, _) = clients.pop().unwrap();
    let (successor, successor_peer) = clients.pop().unwrap();
    host.bind_world(1).unwrap();
    let binding = client.bind_world(2).unwrap();
    let successor_binding = successor.bind_world(3).unwrap();
    assert!(
        client
            .submit_chat(b"keep through migration".to_vec(), None)
            .unwrap()
    );
    let retained = chat_lines(&client, 1).lines;
    assert_eq!(chat_lines(&successor, 1).lines, retained);
    drop(host);
    let deadline = Instant::now() + WAIT;
    let mut promoted = false;
    let mut resumed = false;
    while !promoted || !resumed {
        while let Some(item) = successor.poll_gameplay() {
            promoted |= matches!(item, network::commands::Gameplay::Promoted { .. });
        }
        while let Some(item) = client.poll_gameplay() {
            resumed |= matches!(item, network::commands::Gameplay::Authority { slot, .. } if slot == successor_peer);
        }
        assert!(
            Instant::now() < deadline,
            "authority handoff was not observed"
        );
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!client.host_lost());
    assert_eq!(client.validate_binding(binding), Ok(()));
    assert_eq!(successor.validate_binding(successor_binding), Ok(()));
    assert_eq!(client.chat_view().unwrap().lines, retained);
    assert_eq!(successor.chat_view().unwrap().lines, retained);
    for handle in [&client, &successor] {
        while let Some(update) = handle.poll() {
            assert!(!matches!(update, Update::Failed(_)), "{update:?}");
        }
    }
}

/// Flush a granted prefix and a removal before closing the real authority link.
fn commit_removal_then_close(host: Handle, removed_peer: u8) -> Vec<Message> {
    let roster = host.chat_view().unwrap().snapshot;
    let player = roster
        .rows
        .iter()
        .filter(|row| {
            matches!(
                row.player.kind,
                network::RowKind::Human | network::RowKind::Ai
            )
        })
        .position(|row| row.peer == Some(removed_peer))
        .unwrap();
    let messages = vec![
        Message::CommandDeadline {
            after: 0,
            tick: 200,
        },
        Message::CommandCommit(network::commands::Commit {
            order: 0,
            due: 225,
            request: network::commands::Request::player_removal(0, player as u8),
        }),
        Message::CommandDeadline {
            after: 1,
            tick: 225,
        },
    ];
    let connections: Vec<_> = {
        let state = host.owner.lock().unwrap();
        state
            .peers
            .iter()
            .enumerate()
            .filter_map(|(slot, peer)| {
                peer.as_ref().map(|peer| Connection {
                    attempt: host.attempt,
                    slot: slot as u8,
                    identity: peer.identity,
                })
            })
            .collect()
    };
    // Queue directly on the same reliable transport so dropping the handle
    // cannot race an unprocessed outgoing worker command.
    for connection in connections {
        for message in &messages {
            host.owner
                .send_reliable(connection, message.clone())
                .unwrap();
        }
    }
    host.owner.flush(host.attempt).unwrap();
    drop(host);
    messages
}

fn wait_for_removed_client_eof(client: &Handle) {
    let deadline = Instant::now() + WAIT;
    while client.owner.lock().unwrap().peers[0].is_some() {
        assert!(Instant::now() < deadline, "host EOF was not observed");
        thread::sleep(Duration::from_millis(2));
    }
    // The worker must retain the binding until simulation-side End. A worker
    // exit here disconnects this channel after prematurely retiring the owner.
    loop {
        match client.updates.recv_timeout(Duration::from_millis(100)) {
            Ok(update) => assert!(!matches!(update, Update::Failed(_)), "{update:?}"),
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(error) => panic!("removed client retired before local End: {error}"),
        }
    }
}

#[test]
fn removed_playing_client_that_loses_the_host_retains_ingress_until_local_end() {
    let (host, mut clients) = playing_peers(1);
    let (client, peer) = clients.pop().unwrap();
    host.bind_world(1).unwrap();
    let binding = client.bind_world(2).unwrap();
    assert_eq!(client.validate_binding(binding), Ok(()));
    // Keep ingress unread until both the prefix and EOF are on the socket.
    let unread = client.owner.lock().unwrap();
    let messages = commit_removal_then_close(host, peer);
    drop(unread);
    wait_for_removed_client_eof(&client);
    assert!(!client.host_lost());
    assert_eq!(client.validate_binding(binding), Ok(()));
    assert_eq!(*client.failure.lock().unwrap(), None);
    let received: Vec<_> = client
        .gameplay
        .try_iter()
        .map(|item| {
            let network::commands::Gameplay::Frame(ingress) = item else {
                panic!("removed client attempted migration: {item:?}");
            };
            assert_eq!(ingress.binding, binding);
            ingress.message
        })
        .collect();
    assert_eq!(received, messages);
}

/// The authority can end at its own removal before a slower client has
/// consumed the committed removal/grant prefix. The replica must still be in
/// Playing when that prefix is admitted into the simulation queue.
#[cfg(feature = "lua4")]
#[test]
fn removed_client_admits_queued_removal_after_host_eof_in_playing_phase() {
    use crate::network::commands::{Adapter, Targets};

    let (host, mut clients) = playing_peers(1);
    let (client, peer) = clients.pop().unwrap();
    host.bind_world(1).unwrap();
    let binding = client.bind_world(2).unwrap();
    let mut replica = Adapter::new(binding, false, peer, vec![Some(0), Some(peer)]).unwrap();
    let unread = client.owner.lock().unwrap();
    commit_removal_then_close(host, peer);
    drop(unread);

    wait_for_removed_client_eof(&client);
    // The observed soak failed here: at sample tick 24400, EOF had retired
    // the binding even though local removal was not due until tick 24425.
    assert_eq!(
        client.send_synchronization(
            binding,
            None,
            Message::StateSample(network::synchronization::Sample {
                sender: 1,
                tick: 200,
                sums: [0; 5],
                round: 0,
                precision: 0,
                available: 0,
            }),
        ),
        Ok(true),
    );
    assert!(
        !client.host_lost(),
        "pending removal must not return to the menu"
    );

    let mut queue = crate::live_commands::Queue::default();
    let mut categories = [[0; 0x17c]; 52];
    let mut pause = crate::pause::State::default();
    let mut tasks = crate::timers::startup_tasks([0; 20]);
    let deadline = Instant::now() + WAIT;
    while replica.deadline() != 225 {
        replica
            .pump(
                &client,
                200,
                &mut queue,
                &mut categories,
                Targets::default(),
                &mut pause,
                &mut tasks,
            )
            .unwrap();
        assert!(Instant::now() < deadline, "removal grant was not admitted");
        thread::sleep(Duration::from_millis(2));
    }
    let queued = queue.snapshot().unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].1, 225);
    assert!(matches!(
        queued[0].4,
        crate::live_commands::Command::Eliminate { slot: 1 }
    ));
    // NetworkFinalize owns final retirement, after this queued command is
    // admitted, rather than the transport's earlier EOF.
    let owner = client.owner;
    drop(client);
    assert_eq!(owner.phase(), Ok(network::Phase::Stopped));
}

#[test]
fn playing_survivor_promotes_past_a_removed_client_when_the_host_leaves() {
    let (host, mut clients) = playing_peers(2);
    let (survivor, survivor_peer) = clients.pop().unwrap();
    let (removed, removed_peer) = clients.pop().unwrap();
    host.bind_world(1).unwrap();
    removed.bind_world(2).unwrap();
    let binding = survivor.bind_world(3).unwrap();
    let directory = survivor.owner.lock().unwrap().directory.clone();
    assert_eq!(
        network::directory::successor(&directory, &[true; SLOTS]),
        Some(removed_peer)
    );
    let removed_unread = removed.owner.lock().unwrap();
    let survivor_unread = survivor.owner.lock().unwrap();
    let messages = commit_removal_then_close(host, removed_peer);
    drop(removed_unread);
    drop(survivor_unread);
    let deadline = Instant::now() + WAIT;
    let mut received = Vec::new();
    loop {
        match survivor.poll_gameplay() {
            Some(network::commands::Gameplay::Frame(ingress)) => received.push(ingress.message),
            Some(network::commands::Gameplay::Promoted {
                binding: seen,
                departed,
            }) => {
                assert_eq!(seen, binding);
                assert!(departed[0]);
                assert!(departed[usize::from(removed_peer)]);
                assert!(!departed[usize::from(survivor_peer)]);
                break;
            }
            _ => (),
        }
        assert!(Instant::now() < deadline, "survivor did not promote");
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(received, messages);
    assert!(!survivor.host_lost());
    assert_eq!(survivor.validate_binding(binding), Ok(()));
    survivor.set_authority(binding, survivor_peer).unwrap();
    while let Some(update) = survivor.poll() {
        assert!(!matches!(update, Update::Failed(_)), "{update:?}");
    }
}

#[cfg(feature = "lua4")]
#[test]
fn playing_worker_orders_real_commits_before_deadlines_and_resumes_retained_tasks() {
    use crate::{
        live_commands,
        network::{
            Message, Transfer,
            commands::{Adapter, Request},
        },
    };
    let (host, client, local_peer) = playing_pair(false);
    let hb = host.bind_world(100).unwrap();
    let cb = client.bind_world(200).unwrap();
    let mut authority = Adapter::new(hb, true, 0, vec![Some(0), Some(local_peer)]).unwrap();
    let mut replica = Adapter::new(cb, false, local_peer, vec![Some(0), Some(local_peer)]).unwrap();
    // The simulated host is already inside its 100..125 grant window.
    authority.admit_deadline(0, 125).unwrap();
    let (mut left, mut right) = (
        live_commands::Queue::default(),
        live_commands::Queue::default(),
    );
    let (mut lp, mut rp) = (
        crate::pause::State::default(),
        crate::pause::State::default(),
    );
    let (mut lt, mut rt) = (
        crate::timers::startup_tasks([0x5a; 20]),
        crate::timers::startup_tasks([0x5a; 20]),
    );
    for category in [7, 8] {
        replica
            .submit(
                &client,
                live_commands::Command::PropertyTransfer {
                    category,
                    owner: 2,
                    amount: 500,
                },
                &mut right,
                &mut [[0; 0x17c]; 52],
                crate::network::commands::Targets::default(),
                100,
            )
            .unwrap();
    }
    let deadline = Instant::now() + WAIT;
    // Don't publish deadline125 before all requests in this test are admitted.
    // Pump at101: the host stamps126; at125 it grants150.
    while left.snapshot().unwrap().len() < 2 {
        authority
            .pump(
                &host,
                101,
                &mut left,
                &mut [[0; 0x17c]; 52],
                crate::network::commands::Targets::default(),
                &mut lp,
                &mut lt,
            )
            .unwrap();
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    authority
        .pump(
            &host,
            125,
            &mut left,
            &mut [[0; 0x17c]; 52],
            crate::network::commands::Targets::default(),
            &mut lp,
            &mut lt,
        )
        .unwrap();
    crate::network::commands::pause_at_limit(&mut rp, &mut rt).unwrap();
    let retained = rt.clone();
    while replica.deadline() < 150 {
        replica
            .pump(
                &client,
                125,
                &mut right,
                &mut [[0; 0x17c]; 52],
                crate::network::commands::Targets::default(),
                &mut rp,
                &mut rt,
            )
            .unwrap();
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(right.snapshot().unwrap().len(), 2);
    assert!(
        right
            .snapshot()
            .unwrap()
            .iter()
            .all(|(_, due, inner, _, _)| *due == 126 && *inner == 126)
    );
    assert_eq!(rp.bytes[1], 0);
    for (paused, resumed) in retained.iter().zip(&rt) {
        assert_eq!(&paused[1..], &resumed[1..]);
    }
    // A later frame at the SAME125 Total cannot commit a new request at150:
    // the client already has permission to run through that deadline.
    replica
        .submit(
            &client,
            live_commands::Command::PropertyTransfer {
                category: 9,
                owner: 2,
                amount: 10,
            },
            &mut right,
            &mut [[0; 0x17c]; 52],
            crate::network::commands::Targets::default(),
            125,
        )
        .unwrap();
    authority
        .pump(
            &host,
            125,
            &mut left,
            &mut [[0; 0x17c]; 52],
            crate::network::commands::Targets::default(),
            &mut lp,
            &mut lt,
        )
        .unwrap();
    assert_eq!(left.snapshot().unwrap().len(), 2);
    while left.snapshot().unwrap().len() < 3 {
        authority
            .pump(
                &host,
                126,
                &mut left,
                &mut [[0; 0x17c]; 52],
                crate::network::commands::Targets::default(),
                &mut lp,
                &mut lt,
            )
            .unwrap();
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(left.snapshot().unwrap()[2].1, 151);
    // Unsupported family reaches an explicit host rejection, never the queue.
    client
        .send_gameplay(
            cb,
            None,
            Message::CommandRequest(Request {
                serial: 10,
                owner: 2,
                kind: 0x0f,
                payload: vec![],
            }),
        )
        .unwrap();
    // Only a modified peer sends an unsupported schema: the authority rejects
    // it and the client leaves the game rather than failing mid-tick.
    while !client.host_lost() {
        authority
            .pump(
                &host,
                126,
                &mut left,
                &mut [[0; 0x17c]; 52],
                crate::network::commands::Targets::default(),
                &mut lp,
                &mut lt,
            )
            .unwrap();
        replica
            .pump(
                &client,
                125,
                &mut right,
                &mut [[0; 0x17c]; 52],
                crate::network::commands::Targets::default(),
                &mut rp,
                &mut rt,
            )
            .unwrap();
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(left.snapshot().unwrap().len(), 3);
    // Bare legacy commits have no global command order and are not an escape
    // hatch into the qualified command schema.
    assert!(
        client
            .send_gameplay(
                cb,
                None,
                Message::Transfer(Transfer {
                    category: 7,
                    owner: 2,
                    amount: 1,
                    due: 150
                })
            )
            .is_err()
    );
}

fn chat_lines(handle: &Handle, count: usize) -> network::chat::View {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(view) = handle.chat_view()
            && view.lines.len() == count
        {
            return view;
        }
        // Never poll here: a lobby update published alongside the awaited
        // line (or before it) is the caller's, and is not published again.
        let failure = handle.failure.lock().unwrap().clone();
        if let Some(error) = failure {
            panic!("{error}");
        }
        assert!(
            Instant::now() < deadline,
            "chat ring did not reach {count} lines"
        );
        thread::sleep(Duration::from_millis(10));
    }
}
fn chat_join(host: &Handle, name: &[u8], token: i8) -> Handle {
    let initial = host.chat_view().unwrap();
    let view = match wait(host, |u| matches!(u, Update::Lobby(_))) {
        Update::Lobby(view) => view,
        _ => unreachable!(),
    };
    let join = spawn_worker(
        owner(),
        Open::Join {
            selection: Selection {
                address: view.address,
                session: session(host.owner, host.attempt).unwrap(),
                snapshot: initial.snapshot,
            },
            name: name.to_vec(),
            token,
            release: crate::executable::release::Release::V1_4,
        },
    )
    .unwrap();
    wait(&join, |u| matches!(u, Update::Lobby(_)));
    join
}
#[test]
fn new_city_reset_ignores_invalid_received_sender_queued_during_start() {
    let (host, client, peer) = playing_pair(false);
    // Start is validated, but neither peer has bound its city yet. A broken
    // authority sender waits in the transport until world binding, then is
    // ignored before the next valid line on the same ordered stream.
    let connection = {
        let state = host.owner.lock().unwrap();
        Connection {
            attempt: host.attempt,
            slot: peer,
            identity: state.peers[usize::from(peer)].as_ref().unwrap().identity,
        }
    };
    host.owner
        .send(
            connection,
            Message::Chat(network::chat::Packet {
                sender: u32::MAX,
                recipients: 0,
                text: b"invalid sender".to_vec(),
            }),
        )
        .unwrap();
    for handle in [&host, &client] {
        handle.bind_world(42).unwrap();
        assert!(handle.chat_view().unwrap().lines.is_empty());
    }
    assert!(client.submit_chat(b"city".to_vec(), None).unwrap());
    for handle in [&host, &client] {
        assert_eq!(chat_lines(handle, 1).lines[0].text, b"Client: city");
        for _ in 0..999 {
            handle.tick_chat();
        }
        assert_eq!(handle.chat_view().unwrap().lines.len(), 1);
        handle.tick_chat();
        assert!(handle.chat_view().unwrap().lines.is_empty());
        handle.validate().unwrap();
    }
}
#[test]
fn chat_submit_transport_receive_ring_group_selected_and_admitted_identity() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    // Keep the initial update for chat_join, which also waits for admission.
    let deadline = Instant::now() + WAIT;
    while host.chat_view().is_none() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    let first = chat_join(&host, b"Blue", 3);
    let second = chat_join(&host, b"Green", 4);
    let deadline = Instant::now() + WAIT;
    while first.chat_view().unwrap().snapshot.capacity().0 != 3 {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    assert!(host.submit_chat(b"lobby".to_vec(), None).unwrap());
    for peer in [&host, &first, &second] {
        let view = chat_lines(peer, 1);
        assert_eq!(view.lines[0].text, b"Host: lobby");
        assert_eq!(view.lines[0].token, 0);
    }
    let first_view = first.chat_view().unwrap();
    let local = first_view
        .snapshot
        .local_row(first_view.local_peer)
        .unwrap();
    let target = first_view
        .snapshot
        .local_row(second.chat_view().unwrap().local_peer)
        .unwrap();
    let mut recipients = network::chat::Recipients::default();
    recipients.all();
    assert_eq!(recipients.0, [true; SLOTS]);
    assert_eq!(recipients.mask(local).count_ones(), 5);
    recipients.clear();
    assert_eq!(recipients.0, [false; SLOTS]);
    assert!(
        !first
            .submit_chat(b"nobody".to_vec(), Some(recipients))
            .unwrap()
    );
    recipients.0[local] = true;
    assert!(
        !first
            .submit_chat(b"self".to_vec(), Some(recipients))
            .unwrap()
    );
    recipients.0[target] = true;
    assert!(
        first
            .submit_chat(b"private".to_vec(), Some(recipients))
            .unwrap()
    );
    for peer in [&first, &second] {
        let view = chat_lines(peer, 2);
        assert_eq!(view.lines[1].text, b"Blue: private");
        assert_eq!((view.lines[1].row, view.lines[1].token), (local, 3));
        let colors = [
            0xffbd0000, 0xff0d00f1, 0xff00bd00, 0xff0000bd, 0xff00bdbd, 0xffbdbd00, 0xffbd00bd,
            0xff7f7f7f, 0xffbd7f00, 0xffbd7f7f,
        ];
        assert_eq!(view.lines[1].color(&colors), 0xff0000bd);
    }
    // The relay host was not selected and did not display the private line.
    assert_eq!(host.chat_view().unwrap().lines.len(), 1);
    assert!(!first.submit_chat(vec![], None).unwrap());
    assert!(first.submit_chat(b"everyone".to_vec(), None).unwrap());
    chat_lines(&host, 2);
    chat_lines(&first, 3);
    chat_lines(&second, 3);
    // Earlier lines follow the sender's current admitted row: a character change
    // recolours them on every peer.
    first
        .action(Action::Character {
            row: local,
            direction: 1,
        })
        .unwrap();
    let deadline = Instant::now() + WAIT;
    let token = loop {
        let token = first.chat_view().unwrap().snapshot.rows[local].player.token;
        if token != 3 {
            break token;
        }
        assert!(Instant::now() < deadline, "character change not admitted");
        thread::sleep(Duration::from_millis(10));
    };
    for peer in [&host, &first, &second] {
        let deadline = Instant::now() + WAIT;
        while peer
            .chat_view()
            .unwrap()
            .lines
            .iter()
            .any(|l| l.row == local && l.token != token)
        {
            assert!(Instant::now() < deadline, "chat line kept stale colour");
            thread::sleep(Duration::from_millis(10));
        }
    }
    // The same worker and identity survive; new-city binding empties the ring.
    first.action(Action::Ready).unwrap();
    second.action(Action::Ready).unwrap();
    wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.start_enabled()),
    );
    host.action(Action::Start).unwrap();
    wait(&host, |u| matches!(u, Update::Prepare(_)));
    let content = network::Content {
        level: settings().level,
        parameter_bits: settings().parameter_bits,
        difficulty: settings().difficulty,
        map_checksum: 0,
        fingerprint: [7; 32],
    };
    host.prepared(Ok(content)).unwrap();
    for peer in [&first, &second] {
        wait(peer, |u| matches!(u, Update::Prepare(_)));
        peer.prepared(Ok(content)).unwrap();
    }
    for peer in [&host, &first, &second] {
        wait(peer, |u| matches!(u, Update::Validated));
        let retained = peer.chat_view().unwrap();
        assert!(!retained.lines.is_empty());
        assert!(peer.bind_world(0).is_err());
        assert_eq!(peer.chat_view().unwrap(), retained);
        peer.bind_world(42).unwrap();
        let city = peer.chat_view().unwrap();
        assert!(city.lines.is_empty());
        assert_eq!(city.snapshot, retained.snapshot);
        assert_eq!(city.local_peer, retained.local_peer);
    }
    // Selected submission after actual binding uses the same production route.
    assert!(
        first
            .submit_chat(b"city".to_vec(), Some(recipients))
            .unwrap()
    );
    chat_lines(&first, 1);
    chat_lines(&second, 1);
    assert!(first.bind_world(42).is_err());
    assert_eq!(first.chat_view().unwrap().lines[0].text, b"Blue: city");
    // A client cannot choose who a line is from: the host attributes it to the admitted
    // connection it arrived on, whatever sender the payload names, and never relays it
    // back to that connection.
    let connection = {
        let state = first.owner.lock().unwrap();
        Connection {
            attempt: first.attempt,
            slot: 0,
            identity: state.peers[0].as_ref().unwrap().identity,
        }
    };
    for sender in [1, 0xdeadbeef] {
        first
            .owner
            .send(
                connection,
                Message::Chat(network::chat::Packet {
                    sender,
                    recipients: 0,
                    text: b"forged".to_vec(),
                }),
            )
            .unwrap();
    }
    for (peer, count) in [(&host, 2), (&second, 3)] {
        let view = chat_lines(peer, count);
        for line in &view.lines[count - 2..] {
            assert_eq!(line.text, b"Blue: forged");
            assert_eq!((line.row, line.token), (local, token));
        }
    }
    // No relay returns to first: its city submit echoed exactly once;
    // no-recipient, self-only and empty submits never occupied the ring.
    thread::sleep(Duration::from_millis(200));
    assert_eq!(first.chat_view().unwrap().lines.len(), 1);
}
#[path = "map_download_tests.rs"]
mod map_download;

/// Pre-start host loss exits the lobby; it never starts an authority handoff.
#[test]
fn lobby_host_loss_leaves_without_promotion() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let probe = spawn_worker(owner(), Open::Probe(initial.address)).unwrap();
    let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
        panic!()
    };
    drop(probe);
    let client = spawn_worker(
        owner(),
        Open::Join {
            selection,
            name: b"Client".to_vec(),
            token: 1,
            release: crate::executable::release::Release::V1_4,
        },
    )
    .unwrap();
    wait(&client, |u| matches!(u, Update::Lobby(_)));
    drop(host);
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(Update::Failed(error)) = client.poll() {
            assert!(error.starts_with("Host connection ended:"), "{error}");
            assert!(!error.contains("migration"));
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    while let Some(item) = client.poll_gameplay() {
        assert!(!matches!(
            item,
            network::commands::Gameplay::Promoted { .. }
        ));
    }
    assert_ne!(client.owner.phase(), Ok(network::Phase::Playing));
}

#[test]
fn startup_directory_uses_reported_ports_and_lobby_admission_order_after_slot_reuse() {
    fn join(address: SocketAddr, token: i8) -> (Handle, u8) {
        let probe = spawn_worker(owner(), Open::Probe(address)).unwrap();
        let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
            panic!()
        };
        drop(probe);
        let client = spawn_worker(
            owner(),
            Open::Join {
                selection,
                name: format!("Client {token}").into_bytes(),
                token,
                release: crate::executable::release::Release::V1_4,
            },
        )
        .unwrap();
        let Update::Lobby(view) = wait(&client, |u| matches!(u, Update::Lobby(_))) else {
            panic!()
        };
        client.action(Action::Ready).unwrap();
        (client, view.local_peer)
    }
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    host.action(Action::Kind(5)).unwrap();
    wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.rows[5].player.kind == network::RowKind::Ai),
    );
    let (first, first_slot) = join(initial.address, 1);
    let (early, early_slot) = join(initial.address, 2);
    drop(first);
    wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.capacity().0 == 2 && v.snapshot.local_row(first_slot).is_none()),
    );
    let (late, late_slot) = join(initial.address, 3);
    assert_eq!(late_slot, first_slot);
    assert!(late_slot < early_slot);
    wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.capacity().0 == 3 && v.snapshot.start_enabled()),
    );
    host.action(Action::Start).unwrap();
    let Update::Prepare(ticket) = wait(&host, |u| matches!(u, Update::Prepare(_))) else {
        panic!()
    };
    assert_eq!(
        ticket.view.snapshot.rows[5].player.kind,
        network::RowKind::Ai
    );
    let content = network::Content {
        level: ticket.view.snapshot.settings.level,
        parameter_bits: ticket.view.snapshot.settings.parameter_bits,
        difficulty: ticket.view.snapshot.settings.difficulty,
        map_checksum: 0,
        fingerprint: [6; 32],
    };
    host.prepared(Ok(content)).unwrap();
    for client in [&early, &late] {
        wait(client, |u| matches!(u, Update::Prepare(_)));
        client.prepared(Ok(content)).unwrap();
    }
    wait(&host, |u| matches!(u, Update::Validated));
    for client in [&early, &late] {
        wait(client, |u| matches!(u, Update::Validated));
    }
    let directory = host.owner.lock().unwrap().directory.clone();
    assert_eq!(
        directory.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
        [(early_slot, 1), (late_slot, 2)]
    );
    for (client, slot) in [(&early, early_slot), (&late, late_slot)] {
        // Validated is emitted only on StartCommit. Its directory must have
        // arrived first on the same ordered link and be stored before binding.
        assert_eq!(client.owner.phase(), Ok(network::Phase::Starting));
        assert_eq!(client.owner.lock().unwrap().directory, directory);
        let address = directory.iter().find(|e| e.0 == slot).unwrap().2;
        assert_eq!(address.ip(), initial.address.ip());
        assert_ne!(address.port(), 0);
        let _socket = std::net::TcpStream::connect_timeout(&address, WAIT).unwrap();
        let binding = client.bind_world(u64::from(slot) + 10).unwrap();
        // A completed connect need not already be visible to nonblocking
        // accept. Wait for the pending socket, as the migration worker does.
        let deadline = Instant::now() + WAIT;
        while client.owner.accept_standby(binding).unwrap().is_none() {
            assert!(
                Instant::now() < deadline,
                "standby connection was not accepted"
            );
            thread::sleep(Duration::from_millis(1));
        }
    }
    assert_eq!(
        network::directory::successor(&directory, &[true; SLOTS]),
        Some(early_slot)
    );
}

/// A later join reuses slot 1, leaving slot 2 as the first successor.
pub(crate) fn playing_reused_slot() -> (Handle, Vec<(Handle, u8)>) {
    fn join(address: SocketAddr, token: i8) -> (Handle, u8) {
        let probe = spawn_worker(owner(), Open::Probe(address)).unwrap();
        let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
            panic!()
        };
        drop(probe);
        let client = spawn_worker(
            owner(),
            Open::Join {
                selection,
                name: format!("Client {token}").into_bytes(),
                token,
                release: crate::executable::release::Release::V1_4,
            },
        )
        .unwrap();
        let Update::Lobby(view) = wait(&client, |u| matches!(u, Update::Lobby(_))) else {
            panic!()
        };
        client.action(Action::Ready).unwrap();
        (client, view.local_peer)
    }
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let (first, first_slot) = join(initial.address, 1);
    let (early, early_slot) = join(initial.address, 2);
    drop(first);
    wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.capacity().0 == 2 && v.snapshot.local_row(first_slot).is_none()),
    );
    let (late, late_slot) = join(initial.address, 3);
    assert_eq!(late_slot, first_slot);
    assert!(late_slot < early_slot);
    wait(
        &host,
        |u| matches!(u, Update::Lobby(v) if v.snapshot.capacity().0 == 3 && v.snapshot.start_enabled()),
    );
    host.action(Action::Start).unwrap();
    let Update::Prepare(ticket) = wait(&host, |u| matches!(u, Update::Prepare(_))) else {
        panic!()
    };
    let content = network::Content {
        level: ticket.view.snapshot.settings.level,
        parameter_bits: ticket.view.snapshot.settings.parameter_bits,
        difficulty: ticket.view.snapshot.settings.difficulty,
        map_checksum: 0,
        fingerprint: [6; 32],
    };
    host.prepared(Ok(content)).unwrap();
    for client in [&early, &late] {
        wait(client, |u| matches!(u, Update::Prepare(_)));
        client.prepared(Ok(content)).unwrap();
    }
    wait(&host, |u| matches!(u, Update::Validated));
    for client in [&early, &late] {
        wait(client, |u| matches!(u, Update::Validated));
    }
    (host, vec![(early, early_slot), (late, late_slot)])
}

#[test]
fn resumed_synchronization_waits_for_the_simulation_promotion_acknowledgment() {
    use network::{commands::Gameplay, synchronization::Sample};
    let (host, mut clients) = playing_peers(2);
    let (late, late_slot) = clients.pop().unwrap();
    let (early, early_slot) = clients.pop().unwrap();
    host.bind_world(1).unwrap();
    let eb = early.bind_world(2).unwrap();
    let lb = late.bind_world(3).unwrap();
    drop(host);
    let end = Instant::now() + WAIT;
    loop {
        if matches!(early.poll_gameplay(), Some(Gameplay::Promoted { .. })) {
            break;
        }
        assert!(Instant::now() < end);
        thread::sleep(Duration::from_millis(5));
    }
    // Promotion only proves the successor has adopted its end. The survivor
    // can still be reading the standby reply, with no application connection
    // to send on. Wait for its adoption too before sending the sample.
    loop {
        if let Some(Gameplay::Authority { binding, slot }) = late.poll_gameplay() {
            assert_eq!(binding, lb);
            assert_eq!(slot, early_slot);
            break;
        }
        late.validate_binding(lb).unwrap();
        assert!(Instant::now() < end, "survivor did not adopt its authority");
        thread::sleep(Duration::from_millis(5));
    }
    let sample = Message::StateSample(Sample {
        sender: 2,
        tick: 200,
        sums: [0; 5],
        round: 0,
        precision: 0,
        available: 0,
    });
    assert!(
        late.send_synchronization(lb, Some(early_slot), sample.clone())
            .unwrap()
    );
    // Prove the sample reached the resumed socket before acknowledging the
    // promotion. A fixed delay could pass without exercising the gate at all
    // when the sending worker was descheduled.
    let end = Instant::now() + WAIT;
    while !early.owner.has_unread_message(late_slot, &sample) {
        assert!(early.poll_synchronization().is_none());
        early.validate_binding(eb).unwrap();
        assert!(Instant::now() < end, "sample did not reach the successor");
        thread::sleep(Duration::from_millis(5));
    }
    assert!(early.poll_synchronization().is_none());
    early.set_authority(eb, early_slot).unwrap();
    let end = Instant::now() + WAIT;
    loop {
        if let Some(ingress) = early.poll_synchronization() {
            assert_eq!(ingress.binding, eb);
            assert_eq!(ingress.connection.slot(), late_slot);
            assert_eq!(ingress.message, sample);
            break;
        }
        assert!(Instant::now() < end);
        thread::sleep(Duration::from_millis(5));
    }
}

fn lobby_view(handle: &Handle, accept: impl Fn(&View) -> bool) -> View {
    let Update::Lobby(view) = wait(handle, |u| matches!(u, Update::Lobby(v) if accept(v))) else {
        panic!("expected lobby")
    };
    view
}
fn join_lobby(owner: &'static Owner, address: SocketAddr, token: i8) -> (Handle, View) {
    let selection = probe_selection(address, WAIT).unwrap();
    let handle = spawn_worker(
        owner,
        Open::Join {
            selection,
            name: format!("Guest {token}").into_bytes(),
            token,
            release: crate::executable::release::Release::V1_4,
        },
    )
    .unwrap();
    let view = lobby_view(&handle, |_| true);
    (handle, view)
}
fn assert_removed(handle: &Handle) {
    wait(handle, |u| matches!(u, Update::Removed));
    assert_eq!(handle.owner.phase(), Ok(network::Phase::Stopped));
    assert!(transport_closed(handle.owner));
    assert!(handle.failure.lock().unwrap().is_none());
    assert!(handle.chat_view().is_none());
    // The successful worker return drops its channels even while the UI still
    // holds the Handle. It must not publish Failed or wait for UI cancellation.
    assert!(matches!(
        handle.updates.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    assert!(handle.poll_gameplay().is_none());
}

#[test]
fn host_replaces_joined_or_ready_guest_and_starts_without_it() {
    for ready in [false, true] {
        let host = spawn_worker(owner(), host_open(settings())).unwrap();
        let initial = lobby_view(&host, |_| true);
        let (removed, first) = join_lobby(owner(), initial.address, 1);
        let row = first.snapshot.local_row(first.local_peer).unwrap();
        let (other, third) = join_lobby(owner(), initial.address, 2);
        other.action(Action::Ready).unwrap();
        if ready {
            removed.action(Action::Ready).unwrap();
        }
        lobby_view(&host, |v| {
            v.snapshot.capacity().0 == 3
                && v.snapshot.rows[row].player.ready == ready
                && v.snapshot.rows[2].player.ready
        });
        host.action(Action::Kind(row)).unwrap();
        assert_removed(&removed);
        let expected = lobby_view(&host, |v| {
            v.snapshot.rows[row].player.kind == network::RowKind::Ai
        });
        let observed = lobby_view(&other, |v| {
            v.snapshot.revision == expected.snapshot.revision
        });
        assert_eq!(observed.snapshot, expected.snapshot);
        assert_eq!(expected.snapshot.rows[row].peer, None);
        assert_eq!(expected.snapshot.rows[row].player.name, names()[1]);
        assert_eq!(expected.snapshot.rows[row].player.token, 1);
        assert!(expected.snapshot.rows[row].player.ready);
        assert!(expected.snapshot.start_enabled());
        host.action(Action::Start).unwrap();
        let Update::Prepare(ticket) = wait(&host, |u| matches!(u, Update::Prepare(_))) else {
            panic!()
        };
        assert_eq!(ticket.view.snapshot, expected.snapshot);
        let content = network::Content {
            level: settings().level,
            parameter_bits: settings().parameter_bits,
            difficulty: settings().difficulty,
            map_checksum: 0,
            fingerprint: [8; 32],
        };
        host.prepared(Ok(content)).unwrap();
        let Update::Prepare(other_ticket) = wait(&other, |u| matches!(u, Update::Prepare(_)))
        else {
            panic!()
        };
        assert_eq!(other_ticket.view.snapshot, ticket.view.snapshot);
        other.prepared(Ok(content)).unwrap();
        for peer in [&host, &other] {
            wait(peer, |u| matches!(u, Update::Validated));
        }
        let directory = host.owner.lock().unwrap().directory.clone();
        assert_eq!(
            directory.iter().map(|e| e.0).collect::<Vec<_>>(),
            vec![third.local_peer]
        );
        assert!(!directory.iter().any(|e| e.0 == first.local_peer));
        host.bind_world(10).unwrap();
        other.bind_world(11).unwrap();
        assert!(removed.poll().is_none());
        assert!(host.failure.lock().unwrap().is_none());
    }
}

#[test]
fn removed_guest_can_rejoin_only_an_open_human_row_without_replacing_the_computer() {
    let mut snapshot = Snapshot::host(settings(), b"Host".to_vec(), 0).unwrap();
    for row in 2..SLOTS {
        snapshot.action(Action::Kind(row), &names()).unwrap();
        snapshot.action(Action::Kind(row), &names()).unwrap();
    }
    let host = spawn_worker(
        owner(),
        Open::Host {
            address: "127.0.0.1:0".parse().unwrap(),
            snapshot,
            token_names: names(),
        },
    )
    .unwrap();
    let initial = lobby_view(&host, |_| true);
    let client_owner = owner();
    let (removed, _) = join_lobby(client_owner, initial.address, 1);
    host.action(Action::Kind(1)).unwrap();
    assert_removed(&removed);
    let replaced = lobby_view(&host, |v| {
        v.snapshot.rows[1].player.kind == network::RowKind::Ai
    });
    let rejected = spawn_worker(
        client_owner,
        Open::Join {
            selection: probe_selection(initial.address, WAIT).unwrap(),
            name: b"Guest".to_vec(),
            token: 1,
            release: crate::executable::release::Release::V1_4,
        },
    )
    .unwrap();
    let Update::Failed(error) = wait(&rejected, |u| matches!(u, Update::Failed(_))) else {
        panic!()
    };
    assert!(error.contains("no open human slots"), "{error}");
    drop(rejected);
    let deadline = Instant::now() + WAIT;
    while host.owner.lock().unwrap().peers.iter().any(Option::is_some) {
        assert!(Instant::now() < deadline, "prior admission did not close");
        thread::sleep(Duration::from_millis(5));
    }
    host.action(Action::Kind(2)).unwrap();
    lobby_view(&host, |v| {
        v.snapshot.rows[2].player.kind == network::RowKind::Open
    });
    let (rejoined, view) = join_lobby(client_owner, initial.address, 1);
    assert_eq!(view.snapshot.local_row(view.local_peer), Some(2));
    assert_eq!(view.snapshot.rows[1], replaced.snapshot.rows[1]);
    // Dropping the removed attempt cannot retire the new session on that owner.
    drop(removed);
    assert_eq!(rejoined.owner.phase(), Ok(network::Phase::Lobby));
    rejoined.action(Action::Ready).unwrap();
    lobby_view(&host, |v| v.snapshot.rows[2].player.ready);
    // Transport slots and roster rows diverge on readmission. Removing that
    // row must still address the newly admitted peer, not its row number.
    assert_ne!(usize::from(view.local_peer), 2);
    host.action(Action::Kind(2)).unwrap();
    assert_removed(&rejoined);
    let again = lobby_view(&host, |v| {
        v.snapshot.rows[2].player.kind == network::RowKind::Ai
    });
    assert_eq!(again.snapshot.rows[1], replaced.snapshot.rows[1]);
    assert!(host.failure.lock().unwrap().is_none());
}

#[test]
fn removed_peers_late_edits_rejoins_chat_failure_and_eof_cannot_affect_the_lobby() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let initial = lobby_view(&host, |_| true);
    // A synthetic peer deliberately keeps its socket open after removal and
    // sends queued messages instead of running the ordinary client cleanup.
    let raw = Owner::new().unwrap();
    let attempt = raw.begin().unwrap();
    raw.connect(attempt, initial.address, WAIT).unwrap();
    let deadline = Instant::now() + WAIT;
    let mut connection = None;
    let mut local_peer = None;
    let mut joined = false;
    while !joined {
        for event in raw.pump(attempt, None).unwrap() {
            match event {
                Event::Connected {
                    connection: c,
                    local_slot,
                } => {
                    connection = Some(c);
                    local_peer = Some(local_slot);
                    raw.send(
                        c,
                        Message::LobbyRequest(Request::Join {
                            name: b"Removed".to_vec(),
                            token: 1,
                            release: crate::executable::release::Release::V1_4,
                        }),
                    )
                    .unwrap();
                }
                Event::Message { message, .. } => {
                    if let Message::Lobby(v) = *message {
                        joined = local_peer.is_some_and(|p| v.local_row(p).is_some());
                    }
                }
                Event::Failed { error, .. } => panic!("{error}"),
            }
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    let connection = connection.unwrap();
    let local_peer = local_peer.unwrap();
    let (other, _) = join_lobby(owner(), initial.address, 2);
    host.action(Action::Kind(1)).unwrap();
    let removed = lobby_view(&host, |v| {
        v.snapshot.rows[1].player.kind == network::RowKind::Ai
    });
    for message in [
        Message::LobbyRequest(Request::Name {
            name: b"Removed late name".to_vec(),
        }),
        Message::LobbyRequest(Request::Edit {
            token: 9,
            ready: true,
        }),
        Message::LobbyRequest(Request::Join {
            name: b"Late rejoin".to_vec(),
            token: 9,
            release: crate::executable::release::Release::V1_4,
        }),
        Message::Chat(network::chat::Packet {
            sender: 0,
            recipients: 0,
            text: b"late".to_vec(),
        }),
        Message::StartFailure,
    ] {
        raw.send_reliable(connection, message).unwrap();
    }
    raw.flush(attempt).unwrap();
    raw.retire(attempt).unwrap();
    // Transport emits complete frames before EOF. Once it has retired this
    // link, every one of the late messages above has passed the worker guard.
    while host.owner.lock().unwrap().peers[usize::from(local_peer)].is_some() {
        assert!(
            Instant::now() < deadline,
            "removed connection did not close"
        );
        thread::sleep(Duration::from_millis(5));
    }
    other.action(Action::Ready).unwrap();
    let current = lobby_view(&host, |v| v.snapshot.rows[2].player.ready);
    assert_eq!(current.snapshot.rows[1], removed.snapshot.rows[1]);
    assert_eq!(current.snapshot.revision, removed.snapshot.revision + 1);
    assert_eq!(current.snapshot.capacity().0, 2);
    assert!(host.chat_view().unwrap().lines.is_empty());
    assert!(other.chat_view().unwrap().lines.is_empty());
    assert!(host.failure.lock().unwrap().is_none());
    assert!(current.snapshot.start_enabled());
}

#[test]
fn removal_followed_by_other_frames_and_host_eof_is_a_successful_deferred_exit() {
    let authority = Owner::new().unwrap();
    let attempt = authority.begin().unwrap();
    let session = [6; 16];
    let address = authority
        .listen(attempt, "127.0.0.1:0".parse().unwrap(), session)
        .unwrap();
    let mut snapshot = Snapshot::host(settings(), b"Host".to_vec(), 0).unwrap();
    authority.advertise(attempt, snapshot.clone()).unwrap();
    let client = spawn_worker(
        owner(),
        Open::Join {
            selection: Selection {
                address,
                session,
                snapshot: snapshot.clone(),
            },
            name: b"Guest".to_vec(),
            token: 1,
            release: crate::executable::release::Release::V1_4,
        },
    )
    .unwrap();
    let deadline = Instant::now() + WAIT;
    let connection = loop {
        let mut joined = None;
        for event in authority.pump(attempt, None).unwrap() {
            match event {
                Event::Connected { connection, .. } => {
                    authority
                        .send(connection, Message::Lobby(snapshot.clone()))
                        .unwrap();
                }
                Event::Message {
                    connection,
                    message,
                } => {
                    if let Message::LobbyRequest(request) = *message {
                        snapshot.request(connection.slot(), request).unwrap();
                        authority
                            .send(connection, Message::Lobby(snapshot.clone()))
                            .unwrap();
                        joined = Some(connection);
                    }
                }
                Event::Failed { error, .. } => panic!("{error}"),
            }
        }
        authority.flush(attempt).unwrap();
        if let Some(connection) = joined {
            break connection;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    };
    lobby_view(&client, |_| true);
    for message in [Message::LobbyRemoved, Message::StartFailure] {
        authority.send_reliable(connection, message).unwrap();
    }
    authority.flush(attempt).unwrap();
    authority.retire(attempt).unwrap();
    assert_removed(&client);
}

#[cfg(feature = "lua4")]
#[test]
fn peer_chat_all_admitted_bytes_and_maximum_length_keep_city_workers_bound() {
    let (host, client, _) = playing_pair(false);
    let binding = host.bind_world(1).unwrap();
    let other = client.bind_world(2).unwrap();
    for text in network::peer_text_test::cases() {
        let Some(text) = network::peer_text_test::received_chat(&text).filter(|t| !t.is_empty())
        else {
            continue;
        };
        assert!(host.submit_chat(text.clone(), None).unwrap());
        let expected = [b"Host: ".as_slice(), &text].concat();
        let deadline = Instant::now() + WAIT;
        loop {
            if client
                .chat_view()
                .is_some_and(|view| view.lines.last().is_some_and(|line| line.text == expected))
            {
                break;
            }
            assert!(Instant::now() < deadline, "missing peer chat {text:?}");
            assert!(client.validate_binding(other).is_ok());
            thread::sleep(Duration::from_millis(5));
        }
        assert!(host.validate_binding(binding).is_ok());
        assert!(client.validate_binding(other).is_ok());
    }
}

#[test]
fn malformed_name_frames_disconnect_only_the_sender_and_keep_the_host_alive() {
    use std::io::{Read, Write};
    fn read_frame(socket: &mut std::net::TcpStream) -> network::Frame {
        let mut bytes = vec![0; network::codec::HEADER];
        socket.read_exact(&mut bytes).unwrap();
        let length = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        assert!(length <= network::codec::MAX_FRAME);
        bytes.resize(network::codec::HEADER + length, 0);
        socket
            .read_exact(&mut bytes[network::codec::HEADER..])
            .unwrap();
        network::codec::decode(&bytes).unwrap()
    }
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let initial = lobby_view(&host, |_| true);
    let (other, other_view) = join_lobby(owner(), initial.address, 2);
    let other_row = other_view
        .snapshot
        .local_row(other_view.local_peer)
        .unwrap();
    let preserved = other_view.snapshot.rows[other_row].clone();
    for (index, name) in [
        vec![b'x'; 32],
        b"control\n".to_vec(),
        vec![0],
        vec![127],
        vec![0x81],
        vec![0x8d],
        vec![0x8f],
        vec![0x90],
        vec![0x9d],
        b"extra row".to_vec(),
    ]
    .into_iter()
    .enumerate()
    {
        let mut socket = std::net::TcpStream::connect_timeout(&initial.address, WAIT).unwrap();
        socket.set_read_timeout(Some(WAIT)).unwrap();
        socket.set_write_timeout(Some(WAIT)).unwrap();
        socket
            .write_all(
                &network::codec::encode(&network::Frame {
                    session: [0; 16],
                    sequence: 0,
                    message: Message::Hello,
                })
                .unwrap(),
            )
            .unwrap();
        let welcome = read_frame(&mut socket);
        let Message::Welcome { slot } = welcome.message else {
            panic!("expected Welcome")
        };
        socket
            .write_all(
                &network::codec::encode(&network::Frame {
                    session: welcome.session,
                    sequence: 0,
                    message: Message::LobbyRequest(Request::Join {
                        name: b"Untrusted".to_vec(),
                        token: 3,
                        release: crate::executable::release::Release::V1_4,
                    }),
                })
                .unwrap(),
            )
            .unwrap();
        loop {
            if let Message::Lobby(snapshot) = read_frame(&mut socket).message
                && snapshot.local_row(slot).is_some()
            {
                break;
            }
        }
        lobby_view(&host, |v| v.snapshot.local_row(slot).is_some());
        let mut bytes = network::codec::encode(&network::Frame {
            session: welcome.session,
            sequence: 1,
            message: Message::LobbyRequest(Request::Name {
                name: b"A".to_vec(),
            }),
        })
        .unwrap();
        bytes[network::codec::HEADER + 1] = name.len() as u8;
        bytes.splice(network::codec::HEADER + 2.., name);
        if index == 9 {
            bytes.push(other_row as u8);
        }
        let length = (bytes.len() - network::codec::HEADER) as u32;
        bytes[8..12].copy_from_slice(&length.to_le_bytes());
        socket.write_all(&bytes).unwrap();
        let removed = lobby_view(&host, |v| v.snapshot.local_row(slot).is_none());
        assert_eq!(removed.snapshot.rows[other_row], preserved);
        assert_eq!(removed.snapshot.rows[0].player.name, b"Host");
        assert!(host.failure.lock().unwrap().is_none());
        assert_eq!(host.owner.phase(), Ok(network::Phase::Lobby));
        // A subsequent owned edit reaches the authority, proving it still processes input.
        other.rename(format!("Other {index}").into_bytes()).unwrap();
        lobby_view(&host, |v| {
            v.snapshot.rows[other_row].player.name == format!("Other {index}").as_bytes()
        });
        other.rename(preserved.player.name.clone()).unwrap();
        lobby_view(&host, |v| v.snapshot.rows[other_row] == preserved);
    }
}

/// Where the host is in starting a match when a client sends it a message it
/// has no business sending.
#[derive(Clone, Copy, Debug)]
enum Stage {
    /// Still in the lobby.
    Lobby,
    /// Start was requested and the host is validating its own content.
    Staging,
    /// Start was sent; the clients have not reported their content ready.
    Prepared,
    /// Everyone validated and the match is running.
    Playing,
}

fn hostile_content() -> network::Content {
    network::Content {
        level: 300001,
        parameter_bits: 10000f32.to_bits(),
        difficulty: 0,
        map_checksum: 0,
        fingerprint: [7; 32],
    }
}

/// A client sends `hostile`; the host loses that client and nothing else.
fn hostile_client_message_costs_only_its_sender(stage: Stage, hostile: Message) {
    let (host, clients, content) = match stage {
        Stage::Lobby => {
            let host = spawn_worker(owner(), host_open(settings())).unwrap();
            let initial = match wait(&host, |u| matches!(u, Update::Lobby(_))) {
                Update::Lobby(view) => view,
                _ => unreachable!(),
            };
            let selection = Selection {
                address: initial.address,
                session: session(host.owner, host.attempt).unwrap(),
                snapshot: initial.snapshot,
            };
            let mut clients = Vec::new();
            for token in [1, 2] {
                let client = spawn_worker(
                    owner(),
                    Open::Join {
                        selection: selection.clone(),
                        name: vec![b'A' + token as u8],
                        token,
                        release: crate::executable::release::Release::V1_4,
                    },
                )
                .unwrap();
                let Update::Lobby(view) = wait(&client, |u| matches!(u, Update::Lobby(_))) else {
                    unreachable!()
                };
                clients.push((client, view.local_peer));
            }
            (host, clients, hostile_content())
        }
        Stage::Staging => preparing_peers(2),
        Stage::Prepared => starting_peers(2),
        Stage::Playing => {
            let (host, clients, content) = starting_peers(2);
            let (host, clients) = validate_peers((host, clients, content));
            (host, clients, content)
        }
    };
    let bad_peer = clients[0].1;
    // A started host reads its peers only once its world is bound.
    let playing_binding = matches!(stage, Stage::Playing).then(|| {
        clients[1].0.bind_world(2).unwrap();
        host.bind_world(1).unwrap()
    });
    let connection = {
        let state = clients[0].0.owner.lock().unwrap();
        Connection {
            attempt: clients[0].0.attempt,
            slot: 0,
            identity: state.peers[0].as_ref().unwrap().identity,
        }
    };
    let phase_before = host.owner.phase();
    clients[0].0.owner.send(connection, hostile).unwrap();
    let deadline = Instant::now() + WAIT;
    while host.owner.lock().unwrap().peers[usize::from(bad_peer)].is_some() {
        assert!(
            host.failure.lock().unwrap().is_none(),
            "{stage:?}: the host failed"
        );
        assert!(Instant::now() < deadline, "{stage:?}: the sender was kept");
        thread::sleep(Duration::from_millis(5));
    }
    assert!(host.failure.lock().unwrap().is_none(), "{stage:?}");
    assert_eq!(host.owner.phase(), phase_before, "{stage:?}");
    assert!(clients[1].0.failure.lock().unwrap().is_none(), "{stage:?}");
    match stage {
        Stage::Lobby => {
            // The bad client loses its link; the healthy one can still chat.
            wait(&clients[0].0, |u| matches!(u, Update::Failed(_)));
            clients[1]
                .0
                .submit_chat(b"healthy after rejection".to_vec(), None)
                .unwrap();
            let view = chat_lines(&host, 1);
            assert!(view.lines[0].text.ends_with(b"healthy after rejection"));
        }
        Stage::Staging => {
            // The start still completes with the player that remains.
            host.prepared(Ok(content)).unwrap();
            wait(&clients[1].0, |u| matches!(u, Update::Prepare(_)));
            clients[1].0.prepared(Ok(content)).unwrap();
            wait(&host, |u| matches!(u, Update::Validated));
            wait(&clients[1].0, |u| matches!(u, Update::Validated));
        }
        Stage::Prepared => {
            clients[1].0.prepared(Ok(content)).unwrap();
            wait(&host, |u| matches!(u, Update::Validated));
            wait(&clients[1].0, |u| matches!(u, Update::Validated));
        }
        Stage::Playing => {
            let binding = playing_binding.unwrap();
            wait_startup_loss(&host, binding, bad_peer);
            assert_eq!(host.validate_binding(binding), Ok(()));
        }
    }
    assert!(host.failure.lock().unwrap().is_none(), "{stage:?}");
    assert!(!host.host_lost(), "{stage:?}");
}

#[test]
fn wire_robustness_unexpected_client_lobby_messages_cannot_end_other_peers_session() {
    for stage in [
        Stage::Lobby,
        Stage::Staging,
        Stage::Prepared,
        Stage::Playing,
    ] {
        for hostile in [
            Message::MapRequest(b"x.lua".to_vec()),
            Message::StartFailure,
            Message::StartReady {
                content: hostile_content(),
                standby_port: 1234,
            },
        ] {
            hostile_client_message_costs_only_its_sender(stage, hostile);
        }
    }
}

/// A worker that does not run, as a stopped or suspended process does not.
fn stall(worker: &Handle) -> mpsc::Sender<()> {
    let (entered, waiting) = mpsc::channel();
    let (release, held) = mpsc::channel();
    let pause = Box::new(move || {
        entered.send(()).unwrap();
        let _ = held.recv_timeout(WAIT);
    });
    assert!(worker.commands.try_send(Command::Pause(pause)).is_ok());
    waiting.recv_timeout(WAIT).unwrap();
    release
}

/// Wait for the worker to publish either an authority role or a lost session.
fn migration_outcome(worker: &Handle) -> Option<network::commands::Gameplay> {
    use network::commands::Gameplay;
    let deadline = Instant::now() + WAIT;
    loop {
        match worker.poll_gameplay() {
            Some(role @ (Gameplay::Promoted { .. } | Gameplay::Authority { .. })) => {
                return Some(role);
            }
            _ if worker.host_lost() => return None,
            _ => (),
        }
        assert!(Instant::now() < deadline, "migration did not settle");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Three humans: one survivor stops while the host is lost, long enough for the
/// other to give it up and carry on alone. Only the other may be authority.
fn given_up_survivor_loses_its_session(stalled_successor: bool) {
    // Long enough for admission on a busy machine, short enough that the
    // stalled peer is given up on well within the test's own bounds.
    let peers = preparing_peers_with(2, false, Duration::from_secs(10));
    let (host, mut clients) = validate_peers(start_peers(peers));
    let (second, _) = clients.pop().unwrap();
    let (first, _) = clients.pop().unwrap();
    host.bind_world(1).unwrap();
    let first_binding = first.bind_world(2).unwrap();
    let second_binding = second.bind_world(3).unwrap();
    let (stalled, binding, other) = if stalled_successor {
        (first, first_binding, second)
    } else {
        (second, second_binding, first)
    };
    let release = stall(&stalled);
    drop(host);
    assert!(matches!(
        migration_outcome(&other),
        Some(network::commands::Gameplay::Promoted { .. })
    ));
    release.send(()).unwrap();
    assert!(
        migration_outcome(&stalled).is_none(),
        "a given-up survivor became a second authority"
    );
    assert!(!other.host_lost());
    // Its city still has granted ticks to play, and their samples to send.
    thread::sleep(Duration::from_millis(100));
    stalled.validate_binding(binding).unwrap();
}

#[test]
fn a_stalled_successor_that_was_given_up_on_loses_its_session() {
    given_up_survivor_loses_its_session(true);
}

#[test]
fn a_stalled_survivor_dropped_by_the_successor_loses_its_session() {
    given_up_survivor_loses_its_session(false);
}

/// A survivor claiming to have given up cannot end a successor that was
/// answering: it is removed like any other survivor that does not resume.
#[test]
fn a_false_give_up_does_not_end_a_responsive_successor() {
    use std::io::Write;
    let (host, mut clients) = playing_peers(2);
    let (liar, liar_slot) = clients.pop().unwrap();
    let (successor, successor_slot) = clients.pop().unwrap();
    host.bind_world(1).unwrap();
    successor.bind_world(2).unwrap();
    let (session, address) = {
        let state = successor.owner.lock().unwrap();
        let entry = state.directory.iter().find(|e| e.0 == successor_slot);
        (state.session.unwrap(), entry.unwrap().2)
    };
    drop(liar);
    let mut socket = std::net::TcpStream::connect(address).unwrap();
    for message in [
        Message::Resume {
            slot: liar_slot,
            next_enqueued: 0,
            deadline: 25,
        },
        Message::ResumeVerdict { follow: false },
    ] {
        let frame = network::Frame {
            session,
            sequence: 0,
            message,
        };
        socket
            .write_all(&network::codec::encode(&frame).unwrap())
            .unwrap();
    }
    drop(host);
    let Some(network::commands::Gameplay::Promoted { departed, .. }) =
        migration_outcome(&successor)
    else {
        panic!("the successor did not take over");
    };
    assert!(departed[usize::from(liar_slot)]);
}

fn probe_session(address: SocketAddr) -> Selection {
    let probe = spawn_worker(owner(), Open::Probe(address)).unwrap();
    let Update::Probed(selection) = wait(&probe, |u| matches!(u, Update::Probed(_))) else {
        panic!()
    };
    selection
}
fn join_as(selection: Selection, release: Release) -> Handle {
    spawn_worker(
        owner(),
        Open::Join {
            selection,
            name: b"Client".to_vec(),
            token: 1,
            release,
        },
    )
    .unwrap()
}

#[test]
fn a_player_of_another_game_version_is_refused_on_both_sides_and_the_lobby_stays_usable() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let selection = probe_session(initial.address);
    // The host advertises the version it plays.
    assert_eq!(selection.snapshot.settings.release, Release::V1_4);
    let guest = join_as(selection.clone(), Release::V1_3);
    let Update::Refused(told_guest) = wait(&guest, |u| matches!(u, Update::Refused(_))) else {
        panic!()
    };
    assert_eq!(
        told_guest,
        engine_wording::version_mismatch_for_guest(Release::V1_4, Release::V1_3)
    );
    let Update::Refused(told_host) = wait(&host, |u| matches!(u, Update::Refused(_))) else {
        panic!()
    };
    assert_eq!(
        told_host,
        "This game is version 1.4 and the player who wants to join has version 1.3. Everyone must have the same version."
    );
    // No row was given: one human, so Start stays disabled.
    let seats = selection.snapshot.capacity();
    assert_eq!(seats.0, 1);
    let still_alone = probe_session(initial.address);
    assert_eq!(still_alone.snapshot.capacity(), seats);
    assert!(!still_alone.snapshot.start_enabled());
    // The host is still in its lobby and a player of the same version can join.
    let friend = join_as(still_alone, Release::V1_4);
    let Update::Lobby(joined) = wait(&friend, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    assert!(joined.snapshot.local_row(joined.local_peer).is_some());
}

#[test]
fn every_pair_of_different_known_game_versions_is_refused_on_both_sides() {
    let known = [Release::V1_0, Release::V1_2, Release::V1_3, Release::V1_4];
    for host_release in known {
        let mut host_settings = settings();
        host_settings.release = host_release;
        let host = spawn_worker(owner(), host_open(host_settings)).unwrap();
        let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
            panic!()
        };
        for guest_release in known.into_iter().filter(|&r| r != host_release) {
            let guest = join_as(probe_session(initial.address), guest_release);
            let Update::Refused(told_guest) = wait(&guest, |u| matches!(u, Update::Refused(_)))
            else {
                panic!()
            };
            let Update::Refused(told_host) = wait(&host, |u| matches!(u, Update::Refused(_)))
            else {
                panic!()
            };
            for text in [&told_guest, &told_host] {
                assert!(text.contains(host_release.label()), "{text}");
                assert!(text.contains(guest_release.label()), "{text}");
            }
        }
    }
}

#[test]
fn a_copy_that_is_not_recognized_is_not_refused_on_version_alone() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let Update::Lobby(initial) = wait(&host, |u| matches!(u, Update::Lobby(_))) else {
        panic!()
    };
    let guest = join_as(probe_session(initial.address), Release::Unrecognized);
    wait(&guest, |u| matches!(u, Update::Lobby(_)));
}

fn probe_outcome(address: SocketAddr, timeout: Duration) -> Update {
    let probe = Handle::spawn_with_timeout(owner(), Open::Probe(address), timeout, None).unwrap();
    wait(&probe, |u| {
        matches!(u, Update::Unreachable(_) | Update::Probed(_))
    })
}

#[test]
fn every_connection_error_gets_a_reason_a_player_can_act_on() {
    use crate::engine_wording::Unreachable;
    use crate::network::transport::Error;
    use std::io::ErrorKind;
    for (error, reason) in [
        (Error::Timeout, Unreachable::NoAnswer),
        (Error::Io(ErrorKind::TimedOut), Unreachable::NoAnswer),
        (
            Error::Io(ErrorKind::ConnectionRefused),
            Unreachable::Refused,
        ),
        (Error::Io(ErrorKind::HostUnreachable), Unreachable::NoRoute),
        (
            Error::Io(ErrorKind::NetworkUnreachable),
            Unreachable::NoRoute,
        ),
        (Error::Handshake, Unreachable::NotThisGame),
        (
            Error::Protocol(network::Error::Version),
            Unreachable::NotThisGame,
        ),
        (Error::Closed, Unreachable::NotThisGame),
        (Error::Io(ErrorKind::PermissionDenied), Unreachable::Other),
    ] {
        assert_eq!(unreachable_reason(error), reason, "{error:?}");
    }
}

#[test]
fn probing_an_address_nobody_listens_on_says_so() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let Update::Unreachable(text) = probe_outcome(address, Duration::from_secs(3)) else {
        panic!("a closed port must not look like a session")
    };
    assert_eq!(
        text,
        engine_wording::unreachable_notice(address, engine_wording::Unreachable::Refused, 3)
    );
    assert!(text.contains(&format!("port {}", address.port())), "{text}");
}

#[test]
fn probing_an_address_that_never_answers_gives_up_after_the_wait_and_says_how_long() {
    // The connection is accepted by the system but nothing ever replies.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let started = Instant::now();
    let Update::Unreachable(text) = probe_outcome(address, Duration::from_secs(1)) else {
        panic!("a silent port must not look like a session")
    };
    assert!(started.elapsed() >= Duration::from_secs(1));
    assert_eq!(
        text,
        engine_wording::unreachable_notice(address, engine_wording::Unreachable::NoAnswer, 1)
    );
    assert!(text.contains("no answer within 1 second."), "{text}");
    drop(listener);
}

#[test]
fn probing_something_that_is_not_a_game_host_says_so() {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket.write_all(&[b'x'; 64]).unwrap();
        thread::sleep(Duration::from_millis(500));
    });
    let Update::Unreachable(text) = probe_outcome(address, Duration::from_secs(3)) else {
        panic!("another service must not look like a session")
    };
    assert_eq!(
        text,
        engine_wording::unreachable_notice(address, engine_wording::Unreachable::NotThisGame, 3)
    );
    server.join().unwrap();
}

/// A host that stalls past the silence limit wakes to find its client gone and
/// already promoted. It must treat the session as lost instead of removing the
/// departed client and continuing to a solo win.
#[test]
fn thawed_host_after_clock_stall_loses_session_instead_of_solo_winning() {
    let (host, clients) = playing_peers(1);
    let (client, _) = &clients[0];
    host.owner.silence_limit(Duration::from_secs(4));
    client.owner.silence_limit(Duration::from_secs(4));
    let host_binding = host.bind_world(1).unwrap();
    client.bind_world(2).unwrap();

    let release = stall(&host);
    // Client times out the silent host and promotes cleanly.
    assert!(matches!(
        migration_outcome(client),
        Some(network::commands::Gameplay::Promoted { .. })
    ));
    let lost = client.silent_peer().expect("client recorded silent host");
    assert!(lost.was_host);
    assert!(!client.host_lost());

    // Host thaws after stalling past its silence limit.
    release.send(()).unwrap();
    let deadline = Instant::now() + WAIT;
    while !host.host_lost() {
        if let Some(network::commands::Gameplay::Lost { .. }) = host.poll_gameplay() {
            panic!("thawed host removed departed client instead of losing the session");
        }
        assert!(
            Instant::now() < deadline,
            "thawed host never marked the session as lost"
        );
        thread::sleep(Duration::from_millis(10));
    }
    assert!(host.silent_peer().is_none());
    assert_eq!(host.session_lost(), Some(SessionLost::Stalled));
    // Binding remains valid until the city drops its Handle.
    thread::sleep(Duration::from_millis(100));
    host.validate_binding(host_binding).unwrap();
    assert!(
        !matches!(
            host.poll_gameplay(),
            Some(network::commands::Gameplay::Lost { .. })
        ),
        "thawed host queued a client removal"
    );
}

/// In a 3-human session, a host that stalls past the silence limit wakes after
/// both clients migrated to a new authority and closed their old links; it
/// loses the session instead of continuing alone.
#[test]
fn thawed_host_in_three_human_session_loses_session_after_clients_migrate() {
    let (host, clients) = playing_peers(2);
    let (first, _) = &clients[0];
    let (second, _) = &clients[1];
    host.owner.silence_limit(Duration::from_secs(4));
    first.owner.silence_limit(Duration::from_secs(4));
    second.owner.silence_limit(Duration::from_secs(4));
    let host_binding = host.bind_world(1).unwrap();
    first.bind_world(2).unwrap();
    second.bind_world(3).unwrap();

    let release = stall(&host);
    assert!(matches!(
        migration_outcome(first),
        Some(network::commands::Gameplay::Promoted { .. })
    ));
    assert!(matches!(
        migration_outcome(second),
        Some(network::commands::Gameplay::Authority { .. })
    ));
    assert!(!first.host_lost());
    assert!(!second.host_lost());

    release.send(()).unwrap();
    let deadline = Instant::now() + WAIT;
    while !host.host_lost() {
        assert!(
            Instant::now() < deadline,
            "thawed 3-human host never marked the session as lost"
        );
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(host.session_lost(), Some(SessionLost::Stalled));
    assert!(host.silent_peer().is_none());
    host.validate_binding(host_binding).unwrap();
}

/// In a 2-human session, a client whose own clock stalled past the silence
/// limit must not self-promote into a solo authority when its link to the host
/// ends, even if no Dropped frame arrived over the closed socket.
#[test]
fn dropped_client_in_two_human_session_does_not_self_promote_after_stall() {
    let (host, clients) = playing_peers(1);
    let (client, _) = &clients[0];
    client.owner.silence_limit(Duration::from_secs(4));
    host.bind_world(1).unwrap();
    let client_binding = client.bind_world(2).unwrap();

    let release = stall(client);
    // Drop the host directly (plain EOF, no Dropped message) while client is stalled.
    drop(host);
    thread::sleep(Duration::from_secs(4));
    release.send(()).unwrap();

    assert!(
        migration_outcome(client).is_none(),
        "stalled client in a 2-human session self-promoted to solo authority"
    );
    assert!(client.host_lost());
    assert_eq!(client.session_lost(), Some(SessionLost::Stalled));
    assert!(client.silent_peer().is_none());
    thread::sleep(Duration::from_millis(100));
    client.validate_binding(client_binding).unwrap();
}

/// When the authority drops a client for silence, the authority sends Dropped
/// before closing the link so even a client whose own clock did not stall past
/// its local threshold does not self-promote.
#[test]
fn dropped_but_running_client_does_not_self_promote() {
    let (host, clients) = playing_peers(1);
    let (client, _) = &clients[0];
    // Host drops quickly (3 s), while client keeps the default 60 s silence
    // limit so only the authority's Dropped message can stop self-promotion.
    host.owner.silence_limit(Duration::from_secs(3));
    host.bind_world(1).unwrap();
    let client_binding = client.bind_world(2).unwrap();

    let release = stall(client);
    let deadline = Instant::now() + WAIT;
    while host.silent_peer().is_none() {
        assert!(
            Instant::now() < deadline,
            "host never dropped silent client"
        );
        thread::sleep(Duration::from_millis(20));
    }
    release.send(()).unwrap();

    assert!(
        migration_outcome(client).is_none(),
        "dropped client self-promoted to solo authority"
    );
    assert!(client.host_lost());
    assert_eq!(client.session_lost(), Some(SessionLost::Dropped));
    assert!(!host.host_lost());
    assert!(host.session_lost().is_none());
    thread::sleep(Duration::from_millis(100));
    client.validate_binding(client_binding).unwrap();
}

/// A host rejects a Dropped frame sent by a client: only the rogue client's
/// link ends, while the host and honest clients keep playing.
#[test]
fn host_rejects_dropped_message_from_client() {
    let (host, clients) = playing_peers(2);
    let (rogue, rogue_slot) = &clients[0];
    let (honest, _) = &clients[1];
    let host_binding = host.bind_world(1).unwrap();
    rogue.bind_world(2).unwrap();
    let honest_binding = honest.bind_world(3).unwrap();

    let host_conn = {
        let state = rogue.owner.lock().unwrap();
        Connection {
            attempt: rogue.attempt,
            slot: 0,
            identity: state.peers[0].as_ref().unwrap().identity,
        }
    };
    rogue.owner.send(host_conn, Message::Dropped).unwrap();

    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(network::commands::Gameplay::Lost { connection, .. }) = host.poll_gameplay()
            && connection.slot() == *rogue_slot
        {
            break;
        }
        assert!(Instant::now() < deadline, "host did not drop rogue client");
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!host.host_lost());
    assert!(host.session_lost().is_none());
    assert!(!honest.host_lost());
    host.validate_binding(host_binding).unwrap();
    honest.validate_binding(honest_binding).unwrap();
}

/// Normal legitimate host crash/quit in a 2-human session still promotes the
/// responsive client cleanly without tripping the split-authority guard.
#[test]
fn legitimate_host_quit_in_two_human_session_still_promotes_cleanly() {
    let (host, clients) = playing_peers(1);
    let (client, _) = &clients[0];
    client.owner.silence_limit(Duration::from_secs(4));
    host.bind_world(1).unwrap();
    client.bind_world(2).unwrap();

    drop(host);
    assert!(matches!(
        migration_outcome(client),
        Some(network::commands::Gameplay::Promoted { .. })
    ));
    assert!(!client.host_lost());
    assert!(client.session_lost().is_none());
}

mod hardening;

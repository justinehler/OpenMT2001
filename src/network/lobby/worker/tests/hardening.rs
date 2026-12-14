//! Hostile and abandoned peers must cost the host nothing but their own link.
use super::*;
use std::io::{Read, Write};
use std::net::TcpStream;

/// A raw TCP peer that speaks the wire protocol by hand.
struct Raw {
    socket: TcpStream,
    session: [u8; 16],
    slot: u8,
    next: u64,
}
impl Raw {
    /// Connect and say `Hello`, without asking for a row.
    fn hello(address: SocketAddr) -> Self {
        let mut socket = TcpStream::connect_timeout(&address, WAIT).unwrap();
        socket.set_read_timeout(Some(WAIT)).unwrap();
        socket.set_write_timeout(Some(WAIT)).unwrap();
        socket
            .write_all(&encode([0; 16], 0, Message::Hello))
            .unwrap();
        let welcome = read_frame(&mut socket).unwrap();
        let Message::Welcome { slot } = welcome.message else {
            panic!("expected Welcome, got {:?}", welcome.message)
        };
        Self {
            socket,
            session: welcome.session,
            slot,
            next: 0,
        }
    }
    /// Connect, join the lobby and wait for the roster that seats this peer.
    fn join(address: SocketAddr, name: &[u8], token: i8) -> Self {
        let mut raw = Self::hello(address);
        raw.send(Message::LobbyRequest(Request::Join {
            name: name.to_vec(),
            token,
            release: crate::executable::release::Release::V1_4,
        }));
        let slot = raw.slot;
        raw.read_until(|m| matches!(m, Message::Lobby(s) if s.local_row(slot).is_some()));
        raw
    }
    fn send(&mut self, message: Message) {
        let bytes = encode(self.session, self.next, message);
        self.next += 1;
        self.socket.write_all(&bytes).unwrap();
    }
    fn read_until(&mut self, mut accept: impl FnMut(&Message) -> bool) -> Message {
        loop {
            let frame = read_frame(&mut self.socket).expect("host closed before the awaited frame");
            if accept(&frame.message) {
                return frame.message;
            }
        }
    }
    /// Read until the host closes the connection.
    fn read_to_end(&mut self) {
        while read_frame(&mut self.socket).is_ok() {}
    }
}
fn encode(session: [u8; 16], sequence: u64, message: Message) -> Vec<u8> {
    network::codec::encode(&network::Frame {
        session,
        sequence,
        message,
    })
    .unwrap()
}
fn read_frame(socket: &mut TcpStream) -> std::io::Result<network::Frame> {
    let mut bytes = vec![0; network::codec::HEADER];
    socket.read_exact(&mut bytes)?;
    let length = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    assert!(length <= network::codec::MAX_FRAME);
    bytes.resize(network::codec::HEADER + length, 0);
    socket.read_exact(&mut bytes[network::codec::HEADER..])?;
    Ok(network::codec::decode(&bytes).unwrap())
}
/// How many peers the host's transport currently holds as admitted.
fn admitted(host: &Handle) -> usize {
    host.owner
        .lock()
        .unwrap()
        .peers
        .iter()
        .filter(|peer| peer.is_some())
        .count()
}
fn until(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !ready() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}
fn assert_host_healthy(host: &Handle) {
    assert!(host.failure.lock().unwrap().is_none());
}

/// A client's StartReady followed at once by its disconnect reaches the host
/// as one receive pass: the message, then a link that is already gone.
#[test]
fn start_ready_followed_at_once_by_disconnect_is_one_lost_peer_not_a_host_failure() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let initial = lobby_view(&host, |_| true);
    let (client, view) = join_lobby(owner(), initial.address, 1);
    let client_peer = view.local_peer;
    client.action(Action::Ready).unwrap();
    let mut raw = Raw::join(initial.address, b"Quitter", 2);
    let raw_peer = raw.slot;
    raw.send(Message::LobbyRequest(Request::ToggleReady));
    lobby_view(&host, |v| {
        v.snapshot.capacity().0 == 3 && v.snapshot.start_enabled()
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
    host.prepared(Ok(content)).unwrap();
    let Message::Start(start) = raw.read_until(|m| matches!(m, Message::Start(_))) else {
        unreachable!()
    };
    // Hold the host's owner so the frame and the close land in one pump.
    let frozen = host.owner.lock().unwrap();
    raw.send(Message::StartReady {
        content: start.content,
        standby_port: 40000,
    });
    drop(raw);
    drop(frozen);
    // The lost peer is dropped from the start; the other player still commits.
    wait(&client, |u| matches!(u, Update::Prepare(_)));
    client.prepared(Ok(content)).unwrap();
    wait(&host, |u| matches!(u, Update::Validated));
    wait(&client, |u| matches!(u, Update::Validated));
    assert_host_healthy(&host);
    assert!(host.owner.lock().unwrap().peers[usize::from(raw_peer)].is_none());
    assert!(host.owner.lock().unwrap().peers[usize::from(client_peer)].is_some());
}

/// Seats cannot be held by sockets that never ask for a lobby row.
#[test]
fn sockets_that_only_say_hello_lose_their_seats_at_the_join_deadline() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let initial = lobby_view(&host, |_| true);
    host.owner.join_deadline(Duration::from_millis(1500));
    // Lift the per-address cap so all five seats fall to this one address.
    host.owner.unclaimed_per_ip(6);
    let mut idle: Vec<Raw> = (0..5).map(|_| Raw::hello(initial.address)).collect();
    assert_eq!(admitted(&host), 5);
    until("the idle sockets pass the join deadline", || {
        admitted(&host) == 0
    });
    for raw in &mut idle {
        raw.read_to_end();
    }
    // A sixth, honest client now joins cleanly.
    let (_guest, view) = join_lobby(owner(), initial.address, 1);
    assert!(view.snapshot.local_row(view.local_peer).is_some());
    assert_host_healthy(&host);
}

/// A claimed seat has nothing left to prove: only unclaimed ones expire.
#[test]
fn a_joined_player_is_not_ended_by_the_join_deadline() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let initial = lobby_view(&host, |_| true);
    host.owner.join_deadline(Duration::from_millis(300));
    let (guest, view) = join_lobby(owner(), initial.address, 1);
    thread::sleep(Duration::from_millis(900));
    assert_eq!(admitted(&host), 1);
    assert!(
        guest
            .chat_view()
            .unwrap()
            .snapshot
            .local_row(view.local_peer)
            .is_some()
    );
    assert_host_healthy(&host);
}

/// One address cannot take every seat: surplus sockets are closed unanswered.
#[test]
fn one_address_cannot_hold_more_than_its_share_of_unclaimed_seats() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let initial = lobby_view(&host, |_| true);
    let mut sockets: Vec<TcpStream> = (0..5)
        .map(|_| {
            let mut socket = TcpStream::connect_timeout(&initial.address, WAIT).unwrap();
            socket.set_read_timeout(Some(WAIT)).unwrap();
            socket
                .write_all(&encode([0; 16], 0, Message::Hello))
                .unwrap();
            socket
        })
        .collect();
    let mut welcomed = 0;
    for socket in &mut sockets {
        if read_frame(socket).is_ok_and(|f| matches!(f.message, Message::Welcome { .. })) {
            welcomed += 1;
        }
    }
    assert_eq!(welcomed, 3);
    assert_eq!(admitted(&host), 3);
    assert_host_healthy(&host);
}

/// A player of another version is told once and disconnected, so it cannot
/// keep filling the host's notices by asking again.
#[test]
fn a_join_from_another_game_version_is_refused_once_and_then_disconnected() {
    let host = spawn_worker(owner(), host_open(settings())).unwrap();
    let initial = lobby_view(&host, |_| true);
    let mut raw = Raw::hello(initial.address);
    raw.send(Message::LobbyRequest(Request::Join {
        name: b"Other".to_vec(),
        token: 1,
        release: crate::executable::release::Release::V1_3,
    }));
    raw.read_until(|m| matches!(m, Message::LobbyDenied));
    raw.read_to_end();
    let Update::Refused(_) = wait(&host, |u| matches!(u, Update::Refused(_))) else {
        unreachable!()
    };
    until("the refused peer is gone", || admitted(&host) == 0);
    assert_host_healthy(&host);
    // The lobby stays usable for a player of the right version.
    let (_guest, view) = join_lobby(owner(), initial.address, 1);
    assert!(view.snapshot.local_row(view.local_peer).is_some());
}

/// A playing client naming another player's row in a Barrier is that client's
/// protocol violation: the host's synchronization pump stays healthy and only
/// the offender loses its link.
#[test]
fn a_barrier_for_another_players_row_drops_only_its_sender() {
    use crate::network::synchronization::Synchronization;
    let (host, clients) = playing_peers(2);
    let (offender, offender_peer) = (&clients[0].0, clients[0].1);
    let (honest, honest_peer) = (&clients[1].0, clients[1].1);
    let hb = host.bind_world(1).unwrap();
    let ob = offender.bind_world(2).unwrap();
    let hon = honest.bind_world(3).unwrap();
    let mut sync = Synchronization::new(
        hb,
        true,
        0,
        vec![Some(0), Some(offender_peer), Some(honest_peer)],
    )
    .unwrap();
    // Row 2 belongs to the other client.
    offender
        .send_synchronization(
            ob,
            None,
            Message::Barrier {
                sender: 2,
                complete: 0,
            },
        )
        .unwrap();
    let mut pause = crate::pause::State::default();
    until("the host drops the offender", || {
        sync.pump(&host, [false; SLOTS], &mut pause, &mut [])
            .expect("a bad Barrier must not fail the host's pump");
        host.owner.lock().unwrap().peers[usize::from(offender_peer)].is_none()
    });
    // The honest client's own row is still accepted and its link stays up.
    honest
        .send_synchronization(
            hon,
            None,
            Message::Barrier {
                sender: 2,
                complete: 0,
            },
        )
        .unwrap();
    let settle = Instant::now() + Duration::from_millis(300);
    while Instant::now() < settle {
        sync.pump(&host, [false; SLOTS], &mut pause, &mut [])
            .expect("the host's pump stays healthy");
        thread::sleep(Duration::from_millis(5));
    }
    assert!(host.owner.lock().unwrap().peers[usize::from(honest_peer)].is_some());
    assert_host_healthy(&host);
    assert_eq!(host.validate_binding(hb), Ok(()));
}

/// The same for a StateSample whose sender row is someone else's.
#[test]
fn a_state_sample_for_another_players_row_drops_only_its_sender() {
    use crate::network::synchronization::{Sample, Synchronization};
    let (host, clients) = playing_peers(2);
    let (offender, offender_peer) = (&clients[0].0, clients[0].1);
    let (honest, honest_peer) = (&clients[1].0, clients[1].1);
    let hb = host.bind_world(1).unwrap();
    let ob = offender.bind_world(2).unwrap();
    let _hon = honest.bind_world(3).unwrap();
    let mut sync = Synchronization::new(
        hb,
        true,
        0,
        vec![Some(0), Some(offender_peer), Some(honest_peer)],
    )
    .unwrap();
    let sample = Sample {
        sender: 2,
        tick: 200,
        sums: [0; 5],
        round: 0,
        precision: 0,
        available: 0,
    };
    offender
        .send_synchronization(ob, None, Message::StateSample(sample))
        .unwrap();
    let mut pause = crate::pause::State::default();
    until("the host drops the offender", || {
        sync.pump(&host, [false; SLOTS], &mut pause, &mut [])
            .expect("a bad StateSample must not fail the host's pump");
        host.owner.lock().unwrap().peers[usize::from(offender_peer)].is_none()
    });
    assert!(host.owner.lock().unwrap().peers[usize::from(honest_peer)].is_some());
    assert_host_healthy(&host);
}

/// Tokens come from the operating system's secure random source: two mints
/// with nothing different between them still differ.
#[test]
fn reconnect_tokens_are_fresh_random_values_even_with_nothing_else_changing() {
    let first = mint_reconnect_token().unwrap();
    let second = mint_reconnect_token().unwrap();
    assert_ne!(first, second);
    let tokens: std::collections::HashSet<_> =
        (0..512).map(|_| mint_reconnect_token().unwrap()).collect();
    assert_eq!(tokens.len(), 512);
    assert!(!tokens.contains(&[0; 16]));
}

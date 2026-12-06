use super::*;
use network::commands::Gameplay;
use std::io::{Read, Write};

fn until(mut accept: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(15);
    while !accept() {
        assert!(Instant::now() < end, "wire backpressure test timed out");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn wire_robustness_long_stalled_gameplay_consumer_resumes_without_loss() {
    let (host, clients, content) = super::tests::preparing_peers_with_buffers(1, true);
    host.prepared(Ok(content)).unwrap();
    for (client, _) in &clients {
        super::tests::wait(client, |u| matches!(u, Update::Prepare(_)));
        client.prepared(Ok(content)).unwrap();
    }
    super::tests::wait(&host, |u| matches!(u, Update::Validated));
    for (client, _) in &clients {
        super::tests::wait(client, |u| matches!(u, Update::Validated));
    }
    host.owner.small_socket_buffers();
    clients[0].0.owner.small_socket_buffers();
    let client = &clients[0].0;
    let binding = host.bind_world(1).unwrap();
    client.bind_world(2).unwrap();
    const COUNT: u32 = 2400;
    for tick in 26..26 + COUNT {
        host.send_gameplay(binding, None, Message::CommandDeadline { after: 0, tick })
            .unwrap();
    }
    // Put the marker on the same producer FIFO. The public synchronization
    // API sends straight to the transport and can overtake queued commands.
    host.gameplay_commands
        .send(Command::Gameplay(
            binding,
            None,
            Box::new(Message::Barrier {
                sender: 0,
                complete: 1,
            }),
        ))
        .unwrap();
    until(|| client.gameplay.bytes() > 0);
    assert!(client.gameplay.bytes() <= GAMEPLAY_CAPACITY);
    assert_eq!(client.owner.phase(), Ok(network::Phase::Playing));
    // A modal or stalled window can stop command consumption for much longer
    // than the worker's 10 ms pass. Keep the real worker and TCP connection
    // alive throughout the pause, then require every accepted frame in order.
    thread::sleep(Duration::from_secs(30));
    assert!(client.gameplay.bytes() <= GAMEPLAY_CAPACITY);
    assert!(client.failure.lock().unwrap().is_none());
    let mut received = Vec::new();
    until(|| {
        while let Some(message) = client.poll_gameplay() {
            match message {
                Gameplay::Frame(ingress) => match ingress.message {
                    Message::CommandDeadline { after: 0, tick } => received.push(tick),
                    message => panic!("unexpected message: {message:?}"),
                },
                message => panic!("unexpected gameplay event: {message:?}"),
            }
        }
        assert!(client.failure.lock().unwrap().is_none());
        received.len() == COUNT as usize
    });
    assert_eq!(received, (26..26 + COUNT).collect::<Vec<_>>());
    // The completion marker follows the stalled gameplay prefix on TCP.
    // The synchronization marker remains ordered after the gameplay prefix.
    until(|| match client.poll_synchronization() {
        Some(ingress) => {
            assert_eq!(
                ingress.message,
                Message::Barrier {
                    sender: 0,
                    complete: 1
                }
            );
            true
        }
        None => false,
    });
}

#[test]
fn wire_robustness_client_synchronization_burst_retained_without_ending_host() {
    let (host, clients) = super::tests::playing_peers(1);
    let (client, slot) = &clients[0];
    host.bind_world(1).unwrap();
    let binding = client.bind_world(2).unwrap();
    const COUNT: usize = 600;
    for index in 0..COUNT {
        client
            .send_synchronization(
                binding,
                None,
                Message::Barrier {
                    sender: *slot,
                    complete: index as u8,
                },
            )
            .unwrap();
    }
    until(|| host.synchronization.bytes() > 0);
    assert!(host.synchronization.bytes() <= SYNCHRONIZATION_CAPACITY);
    assert_eq!(host.owner.phase(), Ok(network::Phase::Playing));
    let mut received = Vec::new();
    until(|| {
        while let Some(ingress) = host.poll_synchronization() {
            let Message::Barrier { sender, complete } = ingress.message else {
                panic!()
            };
            assert_eq!(sender, *slot);
            received.push(complete);
        }
        assert!(host.failure.lock().unwrap().is_none());
        received.len() == COUNT
    });
    assert_eq!(received, (0..COUNT).map(|n| n as u8).collect::<Vec<_>>());
}

#[test]
fn stalled_successor_detects_eof_and_reforms_star_before_consumer_resumes() {
    let (host, clients) = super::tests::playing_peers(2);
    let (successor, successor_slot) = &clients[0];
    let survivor = &clients[1].0;
    let binding = host.bind_world(1).unwrap();
    successor.bind_world(2).unwrap();
    survivor.bind_world(3).unwrap();
    const COUNT: u32 = 2400;
    for tick in 26..26 + COUNT {
        host.send_gameplay(binding, None, Message::CommandDeadline { after: 0, tick })
            .unwrap();
    }
    // A marker on the same TCP stream proves the complete prefix is queued
    // without polling either gameplay consumer. This exceeds the old 256-item
    // read-pause threshold deterministically, independent of socket timing.
    super::tests::gameplay_fence(&host, binding, successor);
    super::tests::gameplay_fence(&host, binding, survivor);
    drop(host);
    let end = Instant::now() + Duration::from_secs(8);
    let mut survivor_frames = 0;
    // The authority change sits behind the whole old-host prefix. Take queued
    // items back to back and sleep only on an empty queue: a sleep per item
    // would time the OS timer (macOS can stretch 1 ms many times over)
    // instead of the reconnection this deadline is about.
    loop {
        match survivor.poll_gameplay() {
            Some(Gameplay::Frame(_)) => survivor_frames += 1,
            Some(Gameplay::Authority { slot, .. }) => {
                assert_eq!(slot, *successor_slot);
                break;
            }
            Some(item) => panic!("unexpected survivor event: {item:?}"),
            None => thread::sleep(Duration::from_millis(1)),
        }
        assert!(
            Instant::now() < end,
            "paused successor missed the rejoin window"
        );
    }
    assert_eq!(survivor_frames, COUNT);
    // The successor has not consumed anything throughout EOF and reconnection.
    // Its complete old-host prefix must still precede promotion.
    for tick in 26..26 + COUNT {
        let Some(Gameplay::Frame(frame)) = successor.poll_gameplay() else {
            panic!("missing prefix")
        };
        assert_eq!(frame.message, Message::CommandDeadline { after: 0, tick });
    }
    until(|| match successor.poll_gameplay() {
        Some(Gameplay::Ceiling { tick, .. }) => {
            assert_eq!(tick, 25 + COUNT);
            true
        }
        None => false,
        item => panic!("unexpected successor event: {item:?}"),
    });
    until(|| match successor.poll_gameplay() {
        Some(Gameplay::Promoted { .. }) => true,
        None => false,
        item => panic!("unexpected successor event: {item:?}"),
    });
    for handle in [successor, survivor] {
        assert!(!handle.host_lost());
        handle.validate().unwrap();
        assert!(handle.failure.lock().unwrap().is_none());
    }
}

#[test]
fn queue_allowance_retains_ten_minutes_of_six_player_bursts_at_four_times_speed() {
    use ingress::Retained;
    let (host, _clients) = super::tests::playing_peers(1);
    let binding = host.bind_world(1).unwrap();
    let message = Message::CommandDeadline { after: 0, tick: 50 };
    let encoded_bytes = network::codec::encode(&network::Frame {
        session: [1; 16],
        sequence: 0,
        message: message.clone(),
    })
    .unwrap()
    .len()
    .max(128);
    let frame = Command::Gameplay(binding, None, Box::new(message));
    // Conservatively allow twenty frames per second per player (120/s total),
    // plus a 64-byte request allocation, for ten minutes without consumption.
    let per_frame = (frame.retained_bytes() + 64 + 64)
        .max(size_of::<Gameplay>() + size_of::<network::commands::Ingress>() + 64 + 64);
    assert!(
        600 * 6 * 20 * per_frame <= GAMEPLAY_CAPACITY,
        "{per_frame} bytes/item"
    );
    assert!(600 * 6 * 20 * encoded_bytes <= network::transport::MAX_PENDING_BYTES);
    eprintln!(
        "stall allowance: {per_frame} bytes/item, 120 items/s, ten minutes within {GAMEPLAY_CAPACITY} bytes"
    );
}

/// A hand-driven client, to put exact frames on the host's socket.
struct RawPeer {
    stream: std::net::TcpStream,
    session: [u8; 16],
    next: u64,
}
impl RawPeer {
    fn join(address: std::net::SocketAddr, token: i8) -> Self {
        let stream = std::net::TcpStream::connect(address).unwrap();
        let mut peer = Self {
            stream,
            session: [0; 16],
            next: 0,
        };
        let hello = peer.frame(Message::Hello);
        peer.write(&hello);
        let mut welcome = [0; network::codec::HEADER + 1];
        peer.stream.read_exact(&mut welcome).unwrap();
        peer.session = network::codec::decode(&welcome).unwrap().session;
        peer.next = 0;
        let join = peer.join_request(token);
        peer.write(&join);
        peer
    }
    fn frame(&mut self, message: Message) -> Vec<u8> {
        let frame = network::Frame {
            session: self.session,
            sequence: self.next,
            message,
        };
        self.next += 1;
        network::codec::encode(&frame).unwrap()
    }
    fn join_request(&mut self, token: i8) -> Vec<u8> {
        self.frame(Message::LobbyRequest(network::lobby::Request::Join {
            name: format!("Raw {token}").into_bytes(),
            token,
            release: crate::executable::release::Release::V1_4,
        }))
    }
    fn write(&mut self, bytes: &[u8]) {
        self.stream.write_all(bytes).unwrap();
    }
}

fn wait_for_humans(host: &Handle, count: usize) {
    super::tests::wait(host, |update| {
        matches!(update, Update::Lobby(view) if view
            .snapshot
            .rows
            .iter()
            .filter(|row| row.player.kind == network::RowKind::Human)
            .count() == count)
    });
}

/// The refusal of a request has nowhere to go once the same receive pass
/// has dropped its link; the lobby carries on without that peer.
#[test]
fn wire_robustness_a_refused_request_before_a_bad_frame_does_not_end_the_host() {
    let (host, address) = super::tests::open_lobby();
    let mut peer = RawPeer::join(address, 1);
    wait_for_humans(&host, 2);
    // Joining twice is refused. Both frames arrive together.
    let mut bytes = peer.join_request(2);
    bytes.extend_from_slice(&[0; network::codec::HEADER]);
    let owner = super::tests::captured_owner(&host);
    let held = owner.lock().unwrap();
    peer.write(&bytes);
    drop(held);
    wait_for_humans(&host, 1);
}

/// A chat line relayed to a player who left in the same receive pass is
/// simply not delivered there.
#[test]
fn wire_robustness_chat_beside_a_departure_does_not_end_the_host() {
    let (host, address) = super::tests::open_lobby();
    let mut talker = RawPeer::join(address, 1);
    wait_for_humans(&host, 2);
    let mut leaver = RawPeer::join(address, 2);
    wait_for_humans(&host, 3);
    let line = talker.frame(Message::Chat(network::chat::Packet {
        sender: 0,
        recipients: 0,
        text: b"hello".to_vec(),
    }));
    let owner = super::tests::captured_owner(&host);
    let held = owner.lock().unwrap();
    talker.write(&line);
    leaver.write(&[0; network::codec::HEADER]);
    drop(held);
    wait_for_humans(&host, 2);
}

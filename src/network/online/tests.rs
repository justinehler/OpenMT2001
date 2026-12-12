use super::*;
use crate::network::{
    Content, Frame, Message, Owner, Phase, Start, Transfer, chat, codec,
    stream::Stream,
    transport::{self, Event},
};
use openmt_online_services::directory::{DirectoryConfig, DirectoryServer};
use openmt_online_services::relay::{RelayConfig, RelayServer};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(5);

fn until(mut predicate: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !predicate() {
        assert!(Instant::now() < deadline, "loopback E2E step timed out");
        thread::sleep(Duration::from_millis(2));
    }
}

fn sample_start(seed: u32) -> Message {
    Message::Start(Start {
        content: Content {
            level: 300001,
            parameter_bits: 10000f32.to_bits(),
            difficulty: 1,
            map_checksum: 0x1234,
            fingerprint: [7; 32],
        },
        seed,
    })
}

struct BufferedStream {
    stream: Stream,
    queued: VecDeque<Vec<u8>>,
    closed: bool,
}

impl BufferedStream {
    fn new(tcp: TcpStream) -> Self {
        Self {
            stream: Stream::new(tcp).unwrap(),
            queued: VecDeque::new(),
            closed: false,
        }
    }

    fn send(&mut self, frame: &Frame) {
        let bytes = codec::encode(frame).unwrap();
        self.stream.enqueue(bytes).unwrap();
        until(|| {
            self.stream.flush().unwrap();
            self.stream.drained()
        });
    }

    fn recv(&mut self) -> Frame {
        if let Some(bytes) = self.queued.pop_front() {
            return codec::decode(&bytes).unwrap();
        }
        until(|| {
            let batch = self.stream.read();
            for bytes in batch.frames {
                self.queued.push_back(bytes);
            }
            if batch.terminal == Some(transport::Error::Closed) {
                self.closed = true;
            } else {
                assert!(
                    batch.terminal.is_none(),
                    "unexpected terminal: {:?}",
                    batch.terminal
                );
            }
            !self.queued.is_empty()
        });
        codec::decode(&self.queued.pop_front().unwrap()).unwrap()
    }

    fn wait_eof(&mut self) {
        if self.closed {
            return;
        }
        until(|| {
            let batch = self.stream.read();
            batch.terminal == Some(transport::Error::Closed)
        });
        self.closed = true;
    }
}

#[test]
fn online_config_has_no_hardcoded_urls() {
    let default = OnlineConfig::default();
    assert!(default.directory_url.is_none());
    assert!(default.relay_url.is_none());
    assert_eq!(default.resolve_relay_addr().unwrap(), None);

    let parsed = OnlineConfig::from_args([
        "--directory-url",
        "http://127.0.0.1:8080",
        "--relay-url",
        "tcp://127.0.0.1:2312",
    ])
    .unwrap();
    assert_eq!(
        parsed.directory_url.as_deref(),
        Some("http://127.0.0.1:8080")
    );
    assert_eq!(
        parsed.resolve_relay_addr().unwrap(),
        Some(SocketAddr::from(([127, 0, 0, 1], 2312)))
    );
}

#[test]
fn e2e_directory_relay_two_clients_lockstep_raw_streams() {
    let dir_handle = DirectoryServer::bind(DirectoryConfig {
        bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        ..DirectoryConfig::default()
    })
    .unwrap()
    .spawn();
    let relay_handle = RelayServer::bind(RelayConfig {
        bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        ..RelayConfig::default()
    })
    .unwrap()
    .spawn();

    let dir_client = DirectoryClient::new(dir_handle.base_url()).unwrap();
    dir_client.healthz().unwrap();

    // Host opens a relay room with ZERO local listening sockets.
    let mut relay_host = RelayHost::create_room(relay_handle.local_addr()).unwrap();
    let room_code = relay_host.room_code().to_owned();

    let reg = LobbyRegistration {
        id: "e2e-raw-room".to_owned(),
        name: "Zero-Port Lockstep".to_owned(),
        map: "downtown".to_owned(),
        players: 1,
        max_players: 3,
        engine_version: "0.1.0".to_owned(),
        join_mode: JoinMode::Relay {
            room_code: room_code.clone(),
        },
        has_password: false,
    };
    let registered = dir_client.register_or_heartbeat(&reg, None).unwrap();

    // Spawn 2 clients that discover the lobby via GET /v1/lobbies and join via relay_join.
    let relay_addr = relay_handle.local_addr();
    let dir_url = dir_handle.base_url();
    let client_threads: Vec<_> = (1u8..=2u8)
        .map(|client_idx| {
            let dir_url = dir_url.clone();
            thread::spawn(move || {
                let client_dir = DirectoryClient::new(&dir_url).unwrap();
                let lobbies = client_dir.list_lobbies().unwrap();
                assert_eq!(lobbies.len(), 1);
                let JoinMode::Relay { room_code } = &lobbies[0].join_mode else {
                    panic!("expected relay join mode");
                };

                let tcp = relay_join(relay_addr, room_code).unwrap();
                let mut stream = BufferedStream::new(tcp);

                // Admission: Hello -> Welcome.
                stream.send(&Frame {
                    session: [0; 16],
                    sequence: 0,
                    message: Message::Hello,
                });
                let welcome = stream.recv();
                let Message::Welcome { slot } = welcome.message else {
                    panic!("expected Welcome");
                };
                assert!(slot == 1 || slot == 2);
                let session = welcome.session;

                let owner = Owner::isolated_for_test().unwrap();
                let attempt = owner.begin().unwrap();
                owner.opened(attempt, session).unwrap();
                let host_conn = owner.adopt(attempt, 0, true).unwrap();

                // Receive Start + StartCommit from host, bind world, exchange lockstep Transfer & Barrier.
                let start_frame = stream.recv();
                let start_msg = owner
                    .receive(host_conn, None, &codec::encode(&start_frame).unwrap())
                    .unwrap();
                assert_eq!(start_msg, sample_start(2001));

                let commit_frame = stream.recv();
                let commit_msg = owner
                    .receive(host_conn, None, &codec::encode(&commit_frame).unwrap())
                    .unwrap();
                assert_eq!(commit_msg, Message::StartCommit);

                owner.begin_start(attempt).unwrap();
                let binding = owner
                    .bind_world(attempt, u64::from(client_idx) + 10)
                    .unwrap();

                let transfer_frame = stream.recv();
                let transfer_msg = owner
                    .receive(
                        host_conn,
                        Some(binding),
                        &codec::encode(&transfer_frame).unwrap(),
                    )
                    .unwrap();
                assert_eq!(
                    transfer_msg,
                    Message::Transfer(Transfer {
                        category: 2,
                        owner: 1,
                        amount: 500,
                        due: 30,
                    })
                );

                // Send Barrier back to host and then close cleanly.
                stream.send(&Frame {
                    session,
                    sequence: 0,
                    message: Message::Barrier {
                        sender: slot,
                        complete: 1,
                    },
                });
                drop(stream);
                owner.retire(attempt).unwrap();
            })
        })
        .collect();

    // Host accepts both peers through the relay and drives the OpenMT2001 wire session.
    let host_owner = Owner::isolated_for_test().unwrap();
    let host_attempt = host_owner.begin().unwrap();
    let session = [0x42; 16];
    host_owner.opened(host_attempt, session).unwrap();

    let mut peer_streams = Vec::new();
    let mut peer_conns = Vec::new();
    for slot in 1u8..=2u8 {
        let tcp = relay_host.accept_stream().unwrap();
        let mut stream = BufferedStream::new(tcp);
        let hello = stream.recv();
        assert_eq!(hello.message, Message::Hello);
        stream.send(&Frame {
            session,
            sequence: 0,
            message: Message::Welcome { slot },
        });
        let conn = host_owner.adopt(host_attempt, slot, false).unwrap();
        peer_streams.push(stream);
        peer_conns.push(conn);
    }

    for stream in &mut peer_streams {
        stream.send(&Frame {
            session,
            sequence: 0,
            message: sample_start(2001),
        });
        stream.send(&Frame {
            session,
            sequence: 1,
            message: Message::StartCommit,
        });
    }
    host_owner.begin_start(host_attempt).unwrap();
    let host_binding = host_owner.bind_world(host_attempt, 1).unwrap();

    for (idx, stream) in peer_streams.iter_mut().enumerate() {
        stream.send(&Frame {
            session,
            sequence: 2,
            message: Message::Transfer(Transfer {
                category: 2,
                owner: 1,
                amount: 500,
                due: 30,
            }),
        });
        let barrier_frame = stream.recv();
        let msg = host_owner
            .receive(
                peer_conns[idx],
                Some(host_binding),
                &codec::encode(&barrier_frame).unwrap(),
            )
            .unwrap();
        assert_eq!(
            msg,
            Message::Barrier {
                sender: peer_conns[idx].slot(),
                complete: 1,
            }
        );

        // Verify clean EOF propagation when the client disconnects.
        stream.wait_eof();
    }

    for handle in client_threads {
        handle.join().unwrap();
    }

    host_owner.retire(host_attempt).unwrap();
    relay_host.close();
    dir_client
        .deregister("e2e-raw-room", &registered.secret_token)
        .unwrap();
    assert!(dir_client.list_lobbies().unwrap().is_empty());
}

#[test]
fn e2e_directory_relay_two_clients_owner_transport() {
    let dir_handle = DirectoryServer::bind(DirectoryConfig {
        bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        ..DirectoryConfig::default()
    })
    .unwrap()
    .spawn();
    let relay_handle = RelayServer::bind(RelayConfig {
        bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        ..RelayConfig::default()
    })
    .unwrap()
    .spawn();

    let dir_client = DirectoryClient::new(dir_handle.base_url()).unwrap();

    // Host starts unmodified network::transport::Owner + RelayHostForwarder.
    let host = Owner::isolated_for_test().unwrap();
    let ha = host.begin().unwrap();
    let local_host_addr = host
        .listen(ha, SocketAddr::from(([127, 0, 0, 1], 0)), [0x77; 16])
        .unwrap();

    let relay_host = RelayHost::create_room(relay_handle.local_addr()).unwrap();
    let mut forwarder = RelayHostForwarder::start(relay_host, local_host_addr);
    let room_code = forwarder.room_code().to_owned();

    // Register relay room in directory (never exposing local_host_addr).
    let mut reg = LobbyRegistration {
        id: "e2e-owner-room".to_owned(),
        name: "Full Transport Room".to_owned(),
        map: "harbour".to_owned(),
        players: 1,
        max_players: 3,
        engine_version: "0.1.0".to_owned(),
        join_mode: JoinMode::Relay { room_code },
        has_password: false,
    };
    let registered = dir_client.register_or_heartbeat(&reg, None).unwrap();

    // 2 clients query directory, get room code, and connect via RelayClientProxy + Owner::connect.
    let listed = dir_client.list_lobbies().unwrap();
    assert_eq!(listed.len(), 1);
    let JoinMode::Relay { room_code } = &listed[0].join_mode else {
        panic!("expected Relay join mode");
    };

    let client1 = Owner::isolated_for_test().unwrap();
    let ca1 = client1.begin().unwrap();
    let proxy1 = RelayClientProxy::connect(relay_handle.local_addr(), room_code, WAIT).unwrap();
    client1.connect(ca1, proxy1.local_addr(), WAIT).unwrap();

    let client2 = Owner::isolated_for_test().unwrap();
    let ca2 = client2.begin().unwrap();
    let proxy2 = RelayClientProxy::connect(relay_handle.local_addr(), room_code, WAIT).unwrap();
    client2.connect(ca2, proxy2.local_addr(), WAIT).unwrap();

    let mut host_peers = Vec::new();
    let (mut c1_conn, mut c2_conn) = (None, None);
    until(|| {
        for event in host.pump(ha, None).unwrap() {
            if let Event::Connected { connection, .. } = event {
                host_peers.push(connection);
            }
        }
        for event in client1.pump(ca1, None).unwrap() {
            if let Event::Connected { connection, .. } = event {
                c1_conn = Some(connection);
            }
        }
        for event in client2.pump(ca2, None).unwrap() {
            if let Event::Connected { connection, .. } = event {
                c2_conn = Some(connection);
            }
        }
        host_peers.len() == 2 && c1_conn.is_some() && c2_conn.is_some()
    });
    assert_eq!(client1.phase(), Ok(Phase::Lobby));
    assert_eq!(client2.phase(), Ok(Phase::Lobby));

    // Heartbeat updated player count in directory.
    reg.players = 3;
    let hb = dir_client
        .register_or_heartbeat(&reg, Some(&registered.secret_token))
        .unwrap();
    assert_eq!(hb.lobby.players, 3);

    // Exchange Start + StartCommit and bind worlds.
    for &peer in &host_peers {
        host.send(peer, sample_start(99)).unwrap();
        host.send(peer, Message::StartCommit).unwrap();
    }
    let (mut c1_msgs, mut c2_msgs) = (Vec::new(), Vec::new());
    until(|| {
        let _ = host.pump(ha, None).unwrap();
        for ev in client1.pump(ca1, None).unwrap() {
            if let Event::Message { message, .. } = ev {
                c1_msgs.push(*message);
            }
        }
        for ev in client2.pump(ca2, None).unwrap() {
            if let Event::Message { message, .. } = ev {
                c2_msgs.push(*message);
            }
        }
        c1_msgs.len() == 2 && c2_msgs.len() == 2
    });
    assert_eq!(c1_msgs, vec![sample_start(99), Message::StartCommit]);
    assert_eq!(c2_msgs, vec![sample_start(99), Message::StartCommit]);

    host.begin_start(ha).unwrap();
    let hb_world = host.bind_world(ha, 100).unwrap();
    client1.begin_start(ca1).unwrap();
    let c1_world = client1.bind_world(ca1, 101).unwrap();
    client2.begin_start(ca2).unwrap();
    let c2_world = client2.bind_world(ca2, 102).unwrap();

    // Bidirectional lockstep Chat & Barrier exchange across the relay.
    let chat_msg = Message::Chat(chat::Packet {
        sender: 0,
        recipients: 0,
        text: b"hello via relay".to_vec(),
    });
    client1.send(c1_conn.unwrap(), chat_msg.clone()).unwrap();
    client2
        .send(
            c2_conn.unwrap(),
            Message::Barrier {
                sender: 2,
                complete: 1,
            },
        )
        .unwrap();

    let mut host_received = Vec::new();
    until(|| {
        let _ = client1.pump(ca1, Some(c1_world)).unwrap();
        let _ = client2.pump(ca2, Some(c2_world)).unwrap();
        for ev in host.pump(ha, Some(hb_world)).unwrap() {
            if let Event::Message { message, .. } = ev {
                host_received.push(*message);
            }
        }
        host_received.len() == 2
    });
    assert!(host_received.contains(&chat_msg));
    assert!(host_received.contains(&Message::Barrier {
        sender: 2,
        complete: 1,
    }));

    // Clean disconnect from both clients -> host observes EOF / connections_ended.
    client1.retire(ca1).unwrap();
    client2.retire(ca2).unwrap();
    drop(proxy1);
    drop(proxy2);

    until(|| {
        let _ = host.pump(ha, Some(hb_world)).unwrap();
        host.connections_ended(hb_world).unwrap()
    });
    assert!(host.connections_ended(hb_world).unwrap());

    host.retire(ha).unwrap();
    forwarder.stop();
    dir_client
        .deregister("e2e-owner-room", &registered.secret_token)
        .unwrap();
    assert!(dir_client.list_lobbies().unwrap().is_empty());
}

#[test]
fn e2e_rejects_bad_room_code_and_room_expiry() {
    let relay_handle = RelayServer::bind(RelayConfig {
        bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        idle_room_ttl: Duration::from_millis(120),
        ..RelayConfig::default()
    })
    .unwrap()
    .spawn();
    let relay_addr = relay_handle.local_addr();

    // Malformed room code (contains ambiguous '0' and '1') fails client-side validation.
    assert!(matches!(
        relay_join(relay_addr, "BAD0-12"),
        Err(RelayError::InvalidRoomCode)
    ));

    // Nonexistent valid room code rejected by relay with NotFound.
    assert!(matches!(
        relay_join(relay_addr, "ZZZZ-99"),
        Err(RelayError::Rejected(RelayErrorCode::NotFound))
    ));

    // Room expires after idle_room_ttl when no peers connect.
    let relay_host = RelayHost::create_room(relay_addr).unwrap();
    let expired_code = relay_host.room_code().to_owned();
    assert_eq!(relay_handle.active_rooms(), 1);

    thread::sleep(Duration::from_millis(200));
    assert_eq!(relay_handle.active_rooms(), 0);
    assert!(matches!(
        relay_join(relay_addr, &expired_code),
        Err(RelayError::Rejected(RelayErrorCode::NotFound))
    ));
    drop(relay_host);
}

#[test]
fn e2e_directory_rejects_invalid_payloads_oversized_body_and_expires() {
    let dir_handle = DirectoryServer::bind(DirectoryConfig {
        bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        lobby_ttl: Duration::from_millis(120),
        max_lobbies: 2,
        max_body_bytes: 512,
        ..DirectoryConfig::default()
    })
    .unwrap()
    .spawn();
    let client = DirectoryClient::new(dir_handle.base_url()).unwrap();

    // Invalid payload: empty name -> 400.
    let invalid_name = LobbyRegistration {
        id: "bad-name".to_owned(),
        name: "   ".to_owned(),
        map: "downtown".to_owned(),
        players: 1,
        max_players: 4,
        engine_version: "0.1.0".to_owned(),
        join_mode: JoinMode::Relay {
            room_code: "ABCD-23".to_owned(),
        },
        has_password: false,
    };
    assert!(matches!(
        client.register_or_heartbeat(&invalid_name, None),
        Err(DirectoryError::HttpStatus { status: 400, .. })
    ));

    // Invalid payload: players > max_players -> 400.
    let invalid_counts = LobbyRegistration {
        id: "bad-count".to_owned(),
        name: "Too Many".to_owned(),
        map: "downtown".to_owned(),
        players: 6,
        max_players: 2,
        engine_version: "0.1.0".to_owned(),
        join_mode: JoinMode::Direct {
            address: "127.0.0.1:2310".to_owned(),
        },
        has_password: false,
    };
    assert!(matches!(
        client.register_or_heartbeat(&invalid_counts, None),
        Err(DirectoryError::HttpStatus { status: 400, .. })
    ));

    // Oversized body (> max_body_bytes) -> 413 Payload Too Large.
    let mut raw = TcpStream::connect(dir_handle.local_addr()).unwrap();
    raw.set_read_timeout(Some(WAIT)).unwrap();
    let giant = "x".repeat(1024);
    let http = format!(
        "POST /v1/lobbies HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        giant.len(),
        giant
    );
    raw.write_all(http.as_bytes()).unwrap();
    raw.flush().unwrap();
    let _ = raw.shutdown(Shutdown::Write);
    let mut response = String::new();
    raw.read_to_string(&mut response).unwrap();
    assert!(
        response.starts_with("HTTP/1.1 413 "),
        "expected 413 response, got: {response}"
    );

    // Register valid lobby, verify auth rejection on bad token, then verify TTL expiry.
    let valid = LobbyRegistration {
        id: "ttl-lobby".to_owned(),
        name: "Expiring Room".to_owned(),
        map: "downtown".to_owned(),
        players: 1,
        max_players: 4,
        engine_version: "0.1.0".to_owned(),
        join_mode: JoinMode::Relay {
            room_code: "ABCD-23".to_owned(),
        },
        has_password: true,
    };
    let created = client.register_or_heartbeat(&valid, None).unwrap();
    assert!(matches!(
        client.deregister("ttl-lobby", "wrong-secret-token-value"),
        Err(DirectoryError::HttpStatus { status: 403, .. })
    ));
    assert_eq!(client.list_lobbies().unwrap().len(), 1);

    thread::sleep(Duration::from_millis(160));
    assert!(client.list_lobbies().unwrap().is_empty());
    assert!(matches!(
        client.deregister("ttl-lobby", &created.secret_token),
        Err(DirectoryError::HttpStatus { status: 404, .. })
    ));
}

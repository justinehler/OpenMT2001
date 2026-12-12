use super::*;
use crate::network::lobby::{
    Settings, Snapshot,
    worker::{Handle, Open, Update},
};

const WAIT: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_millis(50);

fn responder() -> Responder {
    Responder::bind((Ipv4Addr::LOCALHOST, 0).into()).unwrap()
}
fn host(responder: Responder) -> (Handle, Selection) {
    let snapshot = Snapshot::host(
        Settings {
            name: b"Discovered game".to_vec(),
            level: 300001,
            parameter_bits: 2f32.to_bits(),
            difficulty: 0,
            map: b"default".to_vec(),
            map_checksum: 0,
            release: crate::executable::release::Release::V1_4,
        },
        b"Host".to_vec(),
        0,
    )
    .unwrap();
    let host = Handle::open_isolated_with_discovery(
        Open::Host {
            address: (Ipv4Addr::LOCALHOST, 0).into(),
            snapshot,
            token_names: std::array::from_fn(|i| vec![b'A' + i as u8]),
        },
        responder,
    )
    .unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        match host.poll() {
            Some(Update::Lobby(view)) => {
                let selection = Selection {
                    address: view.address,
                    session: [0; 16],
                    snapshot: view.snapshot,
                };
                return (host, selection);
            }
            Some(Update::Failed(error)) => panic!("{error}"),
            _ => (),
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
}
fn wait_browser(browser: &Browser, ready: impl Fn(&[Selection]) -> bool) -> Vec<Selection> {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(selections) = browser.poll()
            && ready(&selections)
        {
            return selections;
        }
        assert!(
            Instant::now() < deadline,
            "discovery did not reach expected list"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn lobby_discovery_matches_direct_probe_and_closed_host_expires() {
    let responder = responder();
    let target = responder.local_addr().unwrap();
    let (host, initial) = host(responder);
    let browser = Browser::with_targets(vec![target], TICK).unwrap();
    let selections = wait_browser(&browser, |s| s.len() == 1);
    let probe = Handle::open_isolated(Open::Probe(initial.address), None).unwrap();
    let deadline = Instant::now() + WAIT;
    let direct = loop {
        match probe.poll() {
            Some(Update::Probed(selection)) => break selection,
            Some(Update::Failed(error)) => panic!("{error}"),
            _ => (),
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(selections, vec![direct]);
    drop(host);
    wait_browser(&browser, |s| s.is_empty());
}

fn receive(socket: &UdpSocket, deadline: Instant) -> Option<Vec<u8>> {
    let mut bytes = [0; 64];
    while Instant::now() < deadline {
        match socket.recv_from(&mut bytes) {
            Ok((size, _)) => return Some(bytes[..size].to_vec()),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => (),
            Err(error) => panic!("{error}"),
        }
        thread::sleep(Duration::from_millis(2));
    }
    None
}

#[test]
fn host_ignores_malformed_and_wrong_version_queries() {
    let responder = responder();
    let target = responder.local_addr().unwrap();
    let (_host, initial) = host(responder);
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    socket.set_nonblocking(true).unwrap();
    let mut version = query();
    version[4] = 2;
    let mut magic = query();
    magic[0] = b'X';
    let mut oversized = query().to_vec();
    oversized.push(0);
    for bytes in [
        &b"bad"[..],
        &version,
        &magic,
        &oversized,
        &query()[..QUERY - 1],
    ] {
        socket.send_to(bytes, target).unwrap();
    }
    assert!(receive(&socket, Instant::now() + Duration::from_millis(75)).is_none());
    socket.send_to(&query(), target).unwrap();
    let reply = receive(&socket, Instant::now() + WAIT).unwrap();
    assert_eq!(endpoint(&reply, target), Some(initial.address));
    assert!(receive(&socket, Instant::now() + Duration::from_millis(25)).is_none());
}

#[test]
fn started_host_does_not_answer() {
    let responder = responder();
    let target = responder.local_addr().unwrap();
    let (host, _) = host(responder);
    host.action(crate::network::lobby::Action::Kind(1)).unwrap();
    host.action(crate::network::lobby::Action::Start).unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        match host.poll() {
            Some(Update::Prepare(ticket)) => {
                host.prepared(Ok(crate::network::Content {
                    level: ticket.view.snapshot.settings.level,
                    parameter_bits: ticket.view.snapshot.settings.parameter_bits,
                    difficulty: ticket.view.snapshot.settings.difficulty,
                    map_checksum: 0,
                    fingerprint: [4; 32],
                }))
                .unwrap();
            }
            Some(Update::Validated) => break,
            Some(Update::Failed(error)) => panic!("{error}"),
            _ => (),
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(host.gameplay_owner().phase().unwrap(), Phase::Starting);
    host.bind_world(1).unwrap();
    assert_eq!(host.gameplay_owner().phase().unwrap(), Phase::Playing);
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    socket.set_nonblocking(true).unwrap();
    socket.send_to(&query(), target).unwrap();
    assert!(receive(&socket, Instant::now() + Duration::from_millis(75)).is_none());
}

#[test]
fn replies_require_exact_size_magic_version_and_nonzero_port() {
    let source = (Ipv4Addr::LOCALHOST, 99).into();
    let mut reply = query().to_vec();
    reply.extend_from_slice(&2310u16.to_le_bytes());
    assert_eq!(
        endpoint(&reply, source),
        Some((Ipv4Addr::LOCALHOST, 2310).into())
    );
    assert!(endpoint(&reply[..7], source).is_none());
    let mut oversized = reply.clone();
    oversized.push(0);
    assert!(endpoint(&oversized, source).is_none());
    reply[0] = 0;
    assert!(endpoint(&reply, source).is_none());
    reply[0] = MAGIC[0];
    reply[4] = 2;
    assert!(endpoint(&reply, source).is_none());
    reply[4] = 1;
    reply[6..].fill(0);
    assert!(endpoint(&reply, source).is_none());
}

#[test]
fn two_addresses_for_one_session_keep_first_address_and_share_expiry() {
    // A deterministic alternative to relying on a second loopback IP, whose
    // routing differs across the Linux, macOS and Windows CI runners.
    let snapshot = Snapshot::host(
        Settings {
            name: b"One session".to_vec(),
            level: 300001,
            parameter_bits: 2f32.to_bits(),
            difficulty: 0,
            map: b"default".to_vec(),
            map_checksum: 0,
            release: crate::executable::release::Release::V1_4,
        },
        b"Host".to_vec(),
        0,
    )
    .unwrap();
    let first = (Ipv4Addr::LOCALHOST, 2310).into();
    let second = (Ipv4Addr::new(192, 168, 1, 2), 2310).into();
    let third = (Ipv4Addr::LOCALHOST, 2312).into();
    let mut entries = Vec::new();
    for (address, session, seen) in [
        (first, [1; 16], 1),
        (second, [1; 16], 2),
        (third, [2; 16], 1),
    ] {
        record_reply(&mut entries, address, seen);
        entries.last_mut().unwrap().selection = Some(Selection {
            address,
            session,
            snapshot: snapshot.clone(),
        });
    }
    assert!(merge_sessions(&mut entries));
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].selection.as_ref().unwrap().address, first);
    assert_eq!(entries[0].addresses, vec![first, second]);
    assert_eq!(entries[0].seen, 2);
    assert_eq!(entries[1].selection.as_ref().unwrap().address, third);
    entries.pop();
    assert_eq!(entries.len(), 1);
    assert!(!merge_sessions(&mut entries));
    for epoch in 3..10 {
        // The first endpoint is silent; replies from the alias keep the row.
        record_reply(&mut entries, second, epoch);
        assert_eq!(entries.len(), 1);
        assert!(epoch.saturating_sub(entries[0].seen) < MISSED_QUERIES);
        assert_eq!(entries[0].selection.as_ref().unwrap().address, first);
    }
    record_reply(&mut entries, first, 10);
    assert_eq!(entries[0].seen, 10);
    assert!(13u64.saturating_sub(entries[0].seen) >= MISSED_QUERIES);
}

#[test]
fn peer_discovery_reply_has_no_text_payload_and_bounds_every_byte() {
    let source = (Ipv4Addr::LOCALHOST, 1234).into();
    let mut reply = query().to_vec();
    reply.extend(2310u16.to_le_bytes());
    for byte in 0..=255 {
        // Metadata appended to an endpoint advertisement is always rejected.
        let mut extra = reply.clone();
        extra.push(byte);
        assert_eq!(endpoint(&extra, source), None);
        for at in 0..QUERY {
            let mut changed = reply.clone();
            changed[at] = byte;
            assert_eq!(
                endpoint(&changed, source).is_some(),
                changed[..QUERY] == query()
            );
        }
        // Port bytes are numbers, never characters or indices into UI data.
        let mut port = reply.clone();
        port[QUERY] = byte;
        let address = endpoint(&port, source).unwrap();
        assert_eq!(address.port(), u16::from_le_bytes([byte, reply[QUERY + 1]]));
    }
}

#[test]
fn peer_lan_and_direct_probe_preserve_all_admitted_code_page_bytes() {
    // Every admitted byte is delivered in a bounded metadata field through
    // actual UDP discovery plus its TCP probe, and through direct TCP probing.
    let bytes = (32..=255).filter(|&b| b != 127).collect::<Vec<u8>>();
    for chunk in bytes.chunks(16) {
        let responder = responder();
        let target = responder.local_addr().unwrap();
        let snapshot = Snapshot::host(
            Settings {
                name: chunk.to_vec(),
                level: 300001,
                parameter_bits: 10000f32.to_bits(),
                difficulty: 0,
                map: chunk.to_vec(),
                map_checksum: 0,
                release: crate::executable::release::Release::V1_4,
            },
            chunk.to_vec(),
            0,
        )
        .unwrap();
        let host = Handle::open_isolated_with_discovery(
            Open::Host {
                address: (Ipv4Addr::LOCALHOST, 0).into(),
                snapshot: snapshot.clone(),
                token_names: std::array::from_fn(|i| vec![b'A' + i as u8]),
            },
            responder,
        )
        .unwrap();
        let deadline = Instant::now() + WAIT;
        let address = loop {
            if let Some(Update::Lobby(view)) = host.poll() {
                break view.address;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        };
        let direct = super::super::lobby::worker::probe_selection(address, WAIT).unwrap();
        assert_eq!(direct.snapshot, snapshot);
        let browser = Browser::with_targets(vec![target], TICK).unwrap();
        let discovered = wait_browser(&browser, |s| s.len() == 1);
        assert_eq!(discovered, vec![direct]);
    }
}

#[test]
fn wire_robustness_fixed_seed_datagrams_and_endpoint_flood_are_bounded() {
    use crate::network::wire_robustness_tests::Random;
    let source = (Ipv4Addr::LOCALHOST, 1234).into();
    let mut random = Random::new(0xd15c_0a11_5eed_1234);
    let mut reply = query().to_vec();
    reply.extend_from_slice(&2310u16.to_le_bytes());
    for _ in 0..4096 {
        let mut bytes = reply.clone();
        bytes.resize(random.next() % 32, 0);
        if !bytes.is_empty() {
            let at = random.next() % bytes.len();
            bytes[at] = random.next() as u8;
        }
        if let Some(address) = endpoint(&bytes, source) {
            assert_eq!(bytes.len(), REPLY);
            assert_eq!(&bytes[..QUERY], query());
            assert_eq!(address.ip(), source.ip());
            assert_ne!(address.port(), 0);
        }
        assert!(endpoint(&bytes, "[::1]:1234".parse().unwrap()).is_none());
    }
    let mut entries = Vec::new();
    for port in 1..=4096 {
        record_reply(&mut entries, (Ipv4Addr::LOCALHOST, port).into(), 1);
        assert!(entries.len() <= MAX_SESSIONS);
    }
}

#[test]
fn wire_robustness_same_session_alias_flood_cannot_grow_retained_state() {
    let snapshot = Snapshot::host(
        Settings {
            name: b"Alias flood".to_vec(),
            level: 300001,
            parameter_bits: 1f32.to_bits(),
            difficulty: 0,
            map: b"test.lua".to_vec(),
            map_checksum: 0,
            release: crate::executable::release::Release::V1_4,
        },
        b"Host".to_vec(),
        0,
    )
    .unwrap();
    let mut entries = Vec::new();
    let first: SocketAddr = (Ipv4Addr::LOCALHOST, 1).into();
    for port in 1..=1024 {
        let address = (Ipv4Addr::LOCALHOST, port).into();
        record_reply(&mut entries, address, u64::from(port));
        entries.last_mut().unwrap().selection = Some(Selection {
            address,
            session: [7; 16],
            snapshot: snapshot.clone(),
        });
        merge_sessions(&mut entries);
        assert_eq!(entries.len(), 1);
        assert!(entries[0].addresses.len() <= MAX_SESSIONS);
        assert_eq!(entries[0].addresses[0], first);
        assert_eq!(entries[0].selection.as_ref().unwrap().address, first);
        assert_eq!(entries[0].seen, u64::from(port));
    }
    // The newest alias still refreshes the original session without a probe.
    record_reply(&mut entries, (Ipv4Addr::LOCALHOST, 1024).into(), 2048);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].seen, 2048);
}

#[test]
fn isolated_host_does_not_respond_to_lan_discovery_port() {
    let snapshot = Snapshot::host(
        Settings {
            name: b"Isolated game".to_vec(),
            level: 300001,
            parameter_bits: 2f32.to_bits(),
            difficulty: 0,
            map: b"default".to_vec(),
            map_checksum: 0,
            release: crate::executable::release::Release::V1_4,
        },
        b"Host".to_vec(),
        0,
    )
    .unwrap();
    let host = Handle::open_isolated(
        Open::Host {
            address: (Ipv4Addr::LOCALHOST, 0).into(),
            snapshot,
            token_names: std::array::from_fn(|i| vec![b'A' + i as u8]),
        },
        None,
    )
    .unwrap();
    let deadline = Instant::now() + WAIT;
    let host_address = loop {
        match host.poll() {
            Some(Update::Lobby(view)) => break view.address,
            Some(Update::Failed(error)) => panic!("{error}"),
            _ => (),
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    };
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(30)))
        .unwrap();
    let target: SocketAddr = (Ipv4Addr::LOCALHOST, DISCOVERY_PORT).into();
    let mut bytes = [0u8; REPLY + 1];
    for _ in 0..5 {
        let _ = socket.send_to(&query(), target);
        while let Ok((size, source)) = socket.recv_from(&mut bytes) {
            if let Some(advertised) = endpoint(&bytes[..size], source) {
                assert_ne!(
                    advertised.port(),
                    host_address.port(),
                    "Handle::open_isolated must not answer UDP :{DISCOVERY_PORT} discovery queries"
                );
            }
        }
    }
    drop(host);
}

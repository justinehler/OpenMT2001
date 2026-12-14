use super::*;
use crate::network::{Content, Error as OwnerError, Start, stream::MAX_OUTPUT_FRAMES};
use std::{io::Write, net::Shutdown, thread};

const WAIT: Duration = Duration::from_secs(3);

/// Inject a broken peer's wire sequence without changing its command serial.
pub(crate) fn send_with_skipped_sequence(owner: &Owner, message: Message) {
    let mut state = owner.lock().unwrap();
    let session = state.session.unwrap();
    let transport = state.transport.as_mut().unwrap();
    let link = transport.links[0].as_mut().unwrap();
    link.next_out += 1;
    let connection = link.connection().unwrap();
    transport.send(connection, session, message, true).unwrap();
}
fn address() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}
fn until(mut step: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !step() {
        assert!(Instant::now() < deadline, "loopback operation timed out");
        thread::sleep(Duration::from_millis(1));
    }
}
fn start(seed: u32) -> Message {
    Message::Start(Start {
        content: Content {
            level: 300001,
            parameter_bits: 10000f32.to_bits(),
            difficulty: 1,
            map_checksum: 0,
            fingerprint: [9; 32],
        },
        seed,
    })
}
fn wire(message: Message, sequence: u64) -> Vec<u8> {
    codec::encode(&Frame {
        session: [7; 16],
        sequence,
        message,
    })
    .unwrap()
}
fn host() -> (Owner, Attempt, SocketAddr) {
    let owner = Owner::new().unwrap();
    let attempt = owner.begin().unwrap();
    let address = owner.listen(attempt, address(), [7; 16]).unwrap();
    (owner, attempt, address)
}
fn connected(events: Vec<Event>) -> Option<Connection> {
    let mut connection = None;
    for event in events {
        match event {
            Event::Connected {
                connection: admitted,
                ..
            } => connection = Some(admitted),
            other => panic!("unexpected admission event: {other:?}"),
        }
    }
    connection
}
fn pair() -> (Owner, Attempt, Connection, Owner, Attempt, Connection) {
    let (host, ha, host_address) = host();
    let client = Owner::new().unwrap();
    let ca = client.begin().unwrap();
    client.connect(ca, host_address, WAIT).unwrap();
    assert_eq!(client.phase(), Ok(Phase::Opening));
    assert_eq!(
        client.listen(ca, address(), [9; 16]),
        Err(Error::Protocol(OwnerError::Phase))
    );
    assert!(client.lock().unwrap().peers.iter().all(Option::is_none));
    let (mut hp, mut cp) = (None, None);
    until(|| {
        if let Some(peer) = connected(host.pump(ha, None).unwrap()) {
            hp = Some(peer);
        }
        for event in client.pump(ca, None).unwrap() {
            let Event::Connected {
                connection,
                local_slot,
            } = event
            else {
                panic!("{event:?}")
            };
            assert_eq!(local_slot, 1);
            assert_eq!(connection.slot(), 0);
            cp = Some(connection);
        }
        hp.is_some() && cp.is_some()
    });
    let hp = hp.unwrap();
    assert_eq!(hp.slot(), 1);
    assert_eq!(client.phase(), Ok(Phase::Lobby));
    // The lobby worker gives an admitted player a row at once: without a row
    // an accepted socket meets its join deadline, which these tests are not about.
    host.claim(hp).unwrap();
    (host, ha, hp, client, ca, cp.unwrap())
}
#[test]
fn transport_end_is_visible_while_simulation_departures_are_deferred() {
    let (host, ha, hp, client, ca, _) = pair();
    host.begin_start(ha).unwrap();
    let binding = host.bind_world(ha, 1).unwrap();
    client.begin_start(ca).unwrap();
    client.bind_world(ca, 2).unwrap();
    let adapter =
        crate::network::commands::Adapter::new(binding, true, 0, vec![Some(0), Some(hp.slot())])
            .unwrap();
    assert!(!host.connections_ended(binding).unwrap());
    client.retire(ca).unwrap();
    // Result presentation does not advance logic through the next authority
    // grant. EOF must be observable before the command adapter admits Lost.
    until(|| {
        host.pump(ha, Some(binding)).unwrap();
        host.connections_ended(binding).unwrap()
    });
    assert!(!adapter.connection_ended(1));
    let wrong = SessionBinding {
        world: 2,
        ..binding
    };
    assert_eq!(host.connections_ended(wrong), Err(OwnerError::World));
    host.retire(ha).unwrap();
    assert_eq!(host.connections_ended(binding), Err(OwnerError::Phase));
}

fn write(socket: &mut TcpStream, bytes: &[u8]) {
    socket.set_nonblocking(true).unwrap();
    let mut at = 0;
    until(|| match socket.write(&bytes[at..]) {
        Ok(0) => panic!("socket closed while writing"),
        Ok(count) => {
            at += count;
            at == bytes.len()
        }
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ) =>
        {
            false
        }
        Err(error) => panic!("{error}"),
    });
}

#[test]
fn actual_loopback_admission_ordered_delivery_and_queue_backpressure() {
    let (host, ha, hp, client, ca, cp) = pair();
    assert!(host.pump(ha, None).unwrap().is_empty()); // idle WouldBlock
    assert!(client.pump(ca, None).unwrap().is_empty());
    for seed in 0..MAX_OUTPUT_FRAMES as u32 {
        host.send(hp, start(seed)).unwrap();
    }
    assert_eq!(host.send(hp, start(99)), Err(Error::QueueFull));
    let mut received = Vec::new();
    until(|| {
        assert!(host.pump(ha, None).unwrap().is_empty());
        for event in client.pump(ca, None).unwrap() {
            let Event::Message {
                connection,
                message,
            } = event
            else {
                panic!("{event:?}")
            };
            assert_eq!(connection, cp);
            received.push(*message);
        }
        received.len() == MAX_OUTPUT_FRAMES
    });
    assert_eq!(
        received,
        (0..MAX_OUTPUT_FRAMES as u32).map(start).collect::<Vec<_>>()
    );
    host.send(hp, start(99)).unwrap();
    until(|| {
        host.pump(ha, None).unwrap();
        let events = client.pump(ca, None).unwrap();
        if events.is_empty() {
            return false;
        }
        assert_eq!(
            events,
            [Event::Message {
                connection: cp,
                message: Box::new(start(99))
            }]
        );
        true
    });
    // A client cannot commit authority data, even through a real admitted socket.
    client.send(cp, start(8)).unwrap();
    until(|| {
        client.pump(ca, None).unwrap();
        let events = host.pump(ha, None).unwrap();
        if events.is_empty() {
            return false;
        }
        assert_eq!(
            events,
            [Event::Failed {
                connection: Some(hp),
                error: Error::Protocol(OwnerError::Peer)
            }]
        );
        true
    });
}

#[test]
fn raw_host_fragments_welcome_then_coalesces_frames_before_mid_frame_disconnect() {
    let listener = TcpListener::bind(address()).unwrap();
    listener.set_nonblocking(true).unwrap();
    let client = Owner::new().unwrap();
    let attempt = client.begin().unwrap();
    client
        .connect(attempt, listener.local_addr().unwrap(), WAIT)
        .unwrap();
    let mut socket = None;
    until(|| match listener.accept() {
        Ok((stream, _)) => {
            socket = Some(stream);
            true
        }
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
        Err(error) => panic!("{error}"),
    });
    let mut socket = socket.unwrap();
    socket.set_nonblocking(true).unwrap();
    socket.set_nodelay(true).unwrap();
    // Flush Hello and verify it through the same framed reader.
    client.pump(attempt, None).unwrap();
    let mut input = Stream::new(socket.try_clone().unwrap()).unwrap();
    until(|| {
        let batch = input.read();
        assert_eq!(batch.terminal, None);
        if batch.frames.is_empty() {
            return false;
        }
        assert_eq!(
            codec::decode(&batch.frames[0]).unwrap().message,
            Message::Hello
        );
        true
    });
    let welcome = wire(Message::Welcome { slot: 4 }, 0);
    let mut peer = None;
    for byte in welcome {
        write(&mut socket, &[byte]);
        for event in client.pump(attempt, None).unwrap() {
            let Event::Connected {
                connection,
                local_slot,
            } = event
            else {
                panic!("{event:?}")
            };
            assert_eq!(local_slot, 4);
            peer = Some(connection);
        }
    }
    until(|| {
        if let Some(connection) = connected(client.pump(attempt, None).unwrap()) {
            peer = Some(connection);
        }
        peer.is_some()
    });
    let peer = peer.unwrap();
    let messages: Vec<_> = (0..3).map(start).collect();
    let mut bytes: Vec<_> = messages
        .iter()
        .enumerate()
        .flat_map(|(i, message)| wire(message.clone(), i as u64))
        .collect();
    bytes.extend_from_slice(&wire(start(3), 3)[..codec::HEADER + 2]);
    write(&mut socket, &bytes);
    socket.shutdown(Shutdown::Write).unwrap();
    let mut events = Vec::new();
    until(|| {
        events.extend(client.pump(attempt, None).unwrap());
        events
            .iter()
            .any(|event| matches!(event, Event::Failed { .. }))
    });
    let mut expected: Vec<_> = messages
        .into_iter()
        .map(|message| Event::Message {
            connection: peer,
            message: Box::new(message),
        })
        .collect();
    expected.push(Event::Failed {
        connection: Some(peer),
        error: Error::Truncated,
    });
    assert_eq!(events, expected);
    assert!(client.lock().unwrap().peers[0].is_none());
}

#[test]
fn invalid_or_incomplete_hello_never_adopts_a_connection() {
    for invalid in [wire(Message::Welcome { slot: 1 }, 0), vec![b'O']] {
        let (host, attempt, address) = host();
        let mut socket = TcpStream::connect_timeout(&address, WAIT).unwrap();
        write(&mut socket, &invalid);
        socket.shutdown(Shutdown::Write).unwrap();
        let mut events = Vec::new();
        until(|| {
            events.extend(host.pump(attempt, None).unwrap());
            !events.is_empty()
        });
        assert!(events.iter().all(|event| matches!(
            event,
            Event::Failed {
                connection: None,
                ..
            }
        )));
        assert!(host.lock().unwrap().peers.iter().all(Option::is_none));
        assert_eq!(host.phase(), Ok(Phase::Lobby));
    }
}

#[test]
fn invalid_welcome_and_timeout_never_adopt_a_connection() {
    for timeout in [false, true] {
        let listener = TcpListener::bind(address()).unwrap();
        let client = Owner::new().unwrap();
        let attempt = client.begin().unwrap();
        client
            .connect(attempt, listener.local_addr().unwrap(), WAIT)
            .unwrap();
        listener.set_nonblocking(true).unwrap();
        let mut socket = None;
        until(|| match listener.accept() {
            Ok((stream, _)) => {
                socket = Some(stream);
                true
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
            Err(error) => panic!("{error}"),
        });
        let mut socket = socket.unwrap();
        client.pump(attempt, None).unwrap(); // send Hello before testing Welcome
        if timeout {
            client.lock().unwrap().transport.as_mut().unwrap().links[0]
                .as_mut()
                .unwrap()
                .deadline = Instant::now();
            write(&mut socket, &wire(Message::Welcome { slot: 1 }, 0));
        } else {
            let mut bad = wire(Message::Welcome { slot: 1 }, 0);
            bad[codec::HEADER] = 0; // client may not be assigned the host slot
            write(&mut socket, &bad);
        }
        let mut events = Vec::new();
        until(|| {
            events.extend(client.pump(attempt, None).unwrap());
            !events.is_empty()
        });
        assert_eq!(
            events,
            [Event::Failed {
                connection: None,
                error: if timeout {
                    Error::Timeout
                } else {
                    Error::Protocol(OwnerError::Peer)
                },
            }]
        );
        assert_eq!(client.phase(), Ok(Phase::Opening));
        assert!(client.lock().unwrap().peers.iter().all(Option::is_none));
    }
}

#[test]
fn stale_connect_result_pump_send_and_cleanup_leave_new_attempt_untouched() {
    let (host, ha, hp, client, ca, cp) = pair();
    // A TCP setup result can arrive after its captured attempt was retired.
    let pending_listener = TcpListener::bind(address()).unwrap();
    let pending_socket =
        TcpStream::connect_timeout(&pending_listener.local_addr().unwrap(), WAIT).unwrap();
    let late = Link::new(pending_socket, Admission::Welcome).unwrap();
    client.retire(ca).unwrap();
    let replacement = client.begin().unwrap();
    let replacement_address = client.listen(replacement, address(), [8; 16]).unwrap();
    assert_eq!(
        client.install_client(ca, late, None),
        Err(Error::Protocol(OwnerError::StaleAttempt))
    );
    assert_eq!(
        client.pump(ca, None),
        Err(Error::Protocol(OwnerError::StaleAttempt))
    );
    assert_eq!(
        client.send(cp, start(1)),
        Err(Error::Protocol(OwnerError::StaleAttempt))
    );
    assert_eq!(client.retire(ca), Err(OwnerError::StaleAttempt));
    assert_eq!(client.phase(), Ok(Phase::Lobby));
    assert_eq!(client.lock().unwrap().session, Some([8; 16]));
    assert_eq!(
        client
            .lock()
            .unwrap()
            .transport
            .as_ref()
            .unwrap()
            .listener
            .as_ref()
            .unwrap()
            .local_addr()
            .unwrap(),
        replacement_address
    );
    // A disconnect from the old remote endpoint affects only that old owner.
    until(|| {
        let events = host.pump(ha, None).unwrap();
        if events.is_empty() {
            return false;
        }
        assert_eq!(
            events,
            [Event::Failed {
                connection: Some(hp),
                error: Error::Closed
            }]
        );
        true
    });
    assert!(client.pump(replacement, None).unwrap().is_empty());
}

#[test]
fn unsolicited_welcome_cannot_admit_before_hello_is_sent() {
    let listener = TcpListener::bind(address()).unwrap();
    let client = Owner::new().unwrap();
    let attempt = client.begin().unwrap();
    let socket = TcpStream::connect_timeout(&listener.local_addr().unwrap(), WAIT).unwrap();
    let probe = socket.try_clone().unwrap();
    let mut link = Link::new(socket, Admission::HelloPending).unwrap();
    link.stream
        .enqueue(
            codec::encode(&Frame {
                session: [0; 16],
                sequence: 0,
                message: Message::Hello,
            })
            .unwrap(),
        )
        .unwrap();
    client.install_client(attempt, link, None).unwrap();
    // The listener is already connected; no accept wait can block this test.
    listener.set_nonblocking(true).unwrap();
    let mut socket = None;
    until(|| match listener.accept() {
        Ok((stream, _)) => {
            socket = Some(stream);
            true
        }
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
        Err(error) => panic!("{error}"),
    });
    write(&mut socket.unwrap(), &wire(Message::Welcome { slot: 1 }, 0));
    // Wait for bytes to arrive without pumping (and thereby sending Hello).
    let mut byte = [0];
    until(|| match probe.peek(&mut byte) {
        Ok(count) => count > 0,
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
        Err(error) => panic!("{error}"),
    });
    assert_eq!(
        client.pump(attempt, None).unwrap(),
        [Event::Failed {
            connection: None,
            error: Error::Handshake
        }]
    );
    assert_eq!(client.phase(), Ok(Phase::Opening));
    assert!(client.lock().unwrap().peers.iter().all(Option::is_none));
}

#[test]
fn reusing_a_disconnected_slot_does_not_revalidate_its_old_connection() {
    let (host, ha, old, client, ca, _) = pair();
    let address = host
        .lock()
        .unwrap()
        .transport
        .as_ref()
        .unwrap()
        .listener
        .as_ref()
        .unwrap()
        .local_addr()
        .unwrap();
    client.retire(ca).unwrap();
    until(|| {
        host.pump(ha, None)
            .unwrap()
            .iter()
            .any(|event| matches!(event, Event::Failed { .. }))
    });
    let client = Owner::new().unwrap();
    let attempt = client.begin().unwrap();
    client.connect(attempt, address, WAIT).unwrap();
    let mut peer = None;
    until(|| {
        if let Some(connection) = connected(host.pump(ha, None).unwrap()) {
            peer = Some(connection);
        }
        connected(client.pump(attempt, None).unwrap());
        peer.is_some() && client.phase() == Ok(Phase::Lobby)
    });
    let peer = peer.unwrap();
    assert_eq!(peer.slot(), old.slot());
    assert_ne!(peer, old);
    assert_eq!(
        host.send(old, start(0)),
        Err(Error::Protocol(OwnerError::Peer))
    );
    host.send(peer, start(0)).unwrap();
    until(|| {
        host.pump(ha, None).unwrap();
        client
            .pump(attempt, None)
            .unwrap()
            .iter()
            .any(|event| matches!(event, Event::Message { message, .. } if message.as_ref() == &start(0)))
    });
}

#[test]
fn construction_write_failure_follows_unread_frames_after_binding() {
    let (host, ha, hp, client, ca, cp) = pair();
    client.send_reliable(cp, Message::StartFailure).unwrap();
    client.flush(ca).unwrap();
    // Inject the failure once the frame is unread in the host's socket, so the
    // ordering doesn't depend on what the platform keeps after a reset.
    until(|| {
        let mut state = host.lock().unwrap();
        let link = state.transport.as_mut().unwrap().links[hp.slot() as usize]
            .as_mut()
            .unwrap();
        let readable = link.stream.has_unread_input();
        if readable {
            link.write_failure = Some(Error::Closed);
        }
        readable
    });
    host.begin_start(ha).unwrap();
    let binding = host.bind_world(ha, 1).unwrap();
    let events = host.pump(ha, Some(binding)).unwrap();
    assert!(
        matches!(&events[..], [
            Event::Message { connection, message }, Event::Failed { connection: Some(lost), .. }
        ] if *connection == hp && message.as_ref() == &Message::StartFailure && *lost == hp),
        "{events:?}"
    );
    assert_eq!(host.phase(), Ok(Phase::Playing));
}

/// A reset may discard input the host had not read (Winsock does), so a real
/// failed write guarantees only one loss, last, with the session still running.
#[test]
fn construction_flush_reports_a_reset_peer_once_without_ending_the_session() {
    let (host, ha, hp, client, ca, cp) = pair();
    client.send_reliable(cp, Message::StartFailure).unwrap();
    client.flush(ca).unwrap();
    client.retire(ca).unwrap();
    until(|| {
        host.send_reliable(hp, start(1)).unwrap();
        host.flush(ha).unwrap();
        host.lock().unwrap().transport.as_ref().unwrap().links[hp.slot() as usize]
            .as_ref()
            .unwrap()
            .write_failure
            .is_some()
    });
    host.begin_start(ha).unwrap();
    let binding = host.bind_world(ha, 1).unwrap();
    let events = host.pump(ha, Some(binding)).unwrap();
    let (last, earlier) = events.split_last().unwrap();
    assert!(
        matches!(last, Event::Failed { connection: Some(lost), .. } if *lost == hp),
        "{events:?}"
    );
    assert!(
        earlier.iter().all(
            |event| matches!(event, Event::Message { connection, message }
            if *connection == hp && message.as_ref() == &Message::StartFailure)
        ),
        "{events:?}"
    );
    assert_eq!(host.phase(), Ok(Phase::Playing));
    assert!(host.pump(ha, Some(binding)).unwrap().is_empty());
}

#[test]
fn reliable_burst_waits_behind_write_window_without_losing_order_or_sequence() {
    let (host, ha, hp, client, ca, cp) = pair();
    for seed in 0..MAX_OUTPUT_FRAMES as u32 {
        host.send(hp, start(seed)).unwrap();
    }
    for seed in MAX_OUTPUT_FRAMES as u32..40 {
        host.send_reliable(hp, start(seed)).unwrap();
    }
    // Empty the original window, leaving pending reliable frames. A bounded
    // send must not overtake them even though the write window has space now.
    host.flush(ha).unwrap();
    assert_eq!(host.send(hp, start(99)), Err(Error::QueueFull));
    host.send_reliable(hp, start(40)).unwrap();
    let mut received = Vec::new();
    until(|| {
        assert!(host.pump(ha, None).unwrap().is_empty());
        for event in client.pump(ca, None).unwrap() {
            let Event::Message {
                connection,
                message,
            } = event
            else {
                panic!("{event:?}")
            };
            assert_eq!(connection, cp);
            received.push(*message);
        }
        received.len() == 41
    });
    assert_eq!(received, (0..41).map(start).collect::<Vec<_>>());
    host.send(hp, start(99)).unwrap();
}

#[test]
fn standby_resume_adopts_own_slot_and_nonzero_authority_with_fresh_sequences() {
    let (host, ha, hp, successor, sa, old_authority) = pair();
    let address = successor.standby(old_authority).unwrap();
    assert_ne!(address.port(), 0);
    assert_eq!(
        address.ip(),
        "127.0.0.1".parse::<std::net::IpAddr>().unwrap()
    );
    assert_eq!(successor.standby(old_authority).unwrap(), address);
    let entries = vec![(1, 0, address), (4, 1, "127.0.0.1:1234".parse().unwrap())];
    successor.store_directory(sa, entries.clone()).unwrap();
    successor.begin_start(sa).unwrap();
    let sb = successor.bind_world(sa, 9).unwrap();
    assert!(successor.accept_standby(sb).unwrap().is_none());

    // A surviving client has no direct old link to the successor. Resume is
    // admitted at slot 1, not at the initial authority's slot zero.
    let survivor = Owner::new().unwrap();
    let ca = survivor.begin().unwrap();
    survivor
        .listen(ca, "127.0.0.1:0".parse().unwrap(), [7; 16])
        .unwrap();
    survivor.store_directory(ca, entries).unwrap();
    survivor.begin_start(ca).unwrap();
    let cb = survivor.bind_world(ca, 10).unwrap();
    let outgoing = TcpStream::connect_timeout(&address, WAIT).unwrap();
    let mut incoming = None;
    until(|| {
        incoming = successor.accept_standby(sb).unwrap();
        incoming.is_some()
    });
    let resumed = successor
        .admit_resume(sb, incoming.unwrap(), [7; 16], 4, false)
        .unwrap();
    let authority = survivor
        .admit_resume(cb, outgoing, [7; 16], 1, true)
        .unwrap();
    assert_eq!(resumed.slot(), 4);
    assert_eq!(authority.slot(), 1);
    successor.validate_connection(sb, resumed, false).unwrap();
    survivor.validate_connection(cb, authority, true).unwrap();
    let barrier = Message::Barrier {
        sender: 1,
        complete: 0,
    };
    successor.send(resumed, barrier.clone()).unwrap();
    until(|| {
        successor.pump(sa, Some(sb)).unwrap();
        let events = survivor.pump(ca, Some(cb)).unwrap();
        if events.is_empty() {
            return false;
        }
        assert_eq!(
            events,
            [Event::Message {
                connection: authority,
                message: Box::new(barrier.clone())
            }]
        );
        true
    });
    // Keep the initial authority link intact: this groundwork does not promote.
    assert!(
        !host.lock().unwrap().peers[usize::from(hp.slot())]
            .as_ref()
            .unwrap()
            .authority
    );
    host.pump(ha, None).unwrap();
}

#[test]
fn standby_resume_refuses_unknown_connected_and_wrong_session_slots() {
    let (_host, _ha, _hp, client, ca, authority) = pair();
    let address = client.standby(authority).unwrap();
    client
        .store_directory(ca, vec![(1, 0, address), (4, 1, address)])
        .unwrap();
    client.begin_start(ca).unwrap();
    let binding = client.bind_world(ca, 42).unwrap();
    for (slot, session, expected) in [
        (2, [7; 16], Err(Error::Protocol(OwnerError::Peer))),
        (4, [8; 16], Err(Error::Protocol(OwnerError::Session))),
        (4, [7; 16], Ok(())),
        (4, [7; 16], Err(Error::Protocol(OwnerError::Peer))),
    ] {
        let _outgoing = TcpStream::connect_timeout(&address, WAIT).unwrap();
        let mut incoming = None;
        until(|| {
            incoming = client.accept_standby(binding).unwrap();
            incoming.is_some()
        });
        assert_eq!(
            client
                .admit_resume(binding, incoming.unwrap(), session, slot, false)
                .map(|_| ()),
            expected
        );
    }
    assert!(client.lock().unwrap().peers[2].is_none());
    assert!(client.lock().unwrap().peers[4].is_some());
}

#[test]
fn wire_robustness_reliable_backlog_failure_is_bounded_and_isolates_one_link() {
    let (host, ha, hp, _client, _ca, _cp) = pair();
    let healthy = Owner::new().unwrap();
    let healthy_attempt = healthy.begin().unwrap();
    let address = host
        .lock()
        .unwrap()
        .transport
        .as_ref()
        .unwrap()
        .listener
        .as_ref()
        .unwrap()
        .local_addr()
        .unwrap();
    healthy.connect(healthy_attempt, address, WAIT).unwrap();
    let mut healthy_peer = None;
    let mut healthy_host = None;
    until(|| {
        for event in host.pump(ha, None).unwrap() {
            if let Event::Connected { connection, .. } = event {
                healthy_peer = Some(connection);
            }
        }
        for event in healthy.pump(healthy_attempt, None).unwrap() {
            if let Event::Connected { connection, .. } = event {
                healthy_host = Some(connection);
            }
        }
        healthy_peer.is_some() && healthy_host.is_some()
    });
    let frame_bytes = codec::encode(&Frame {
        session: [1; 16],
        sequence: 0,
        message: start(1),
    })
    .unwrap()
    .len();
    let max_frames = MAX_PENDING_BYTES / frame_bytes;
    for _ in 0..max_frames + MAX_OUTPUT_FRAMES + 100 {
        host.send_reliable(hp, start(1)).unwrap();
    }
    {
        let state = host.lock().unwrap();
        let link = state.transport.as_ref().unwrap().links[hp.slot() as usize]
            .as_ref()
            .unwrap();
        assert_eq!(link.pending.len(), max_frames);
        assert_eq!(link.pending_bytes, max_frames * frame_bytes);
        assert!(link.pending_bytes <= MAX_PENDING_BYTES);
        assert_eq!(link.write_failure, Some(Error::QueueFull));
        assert_eq!(link.next_out, (max_frames + MAX_OUTPUT_FRAMES) as u64);
    }
    let events = host.pump(ha, None).unwrap();
    assert_eq!(
        events,
        [Event::Failed {
            connection: Some(hp),
            error: Error::QueueFull
        }]
    );
    healthy
        .send(
            healthy_host.unwrap(),
            Message::LobbyRequest(super::super::lobby::Request::ToggleReady),
        )
        .unwrap();
    until(|| {
        healthy.pump(healthy_attempt, None).unwrap();
        host.pump(ha, None).unwrap().iter().any(|event| {
            matches!(event,
                Event::Message { connection, message } if Some(*connection) == healthy_peer
                && **message == Message::LobbyRequest(super::super::lobby::Request::ToggleReady)
            )
        })
    });
    assert_eq!(host.phase(), Ok(Phase::Lobby));
}

#[test]
fn wire_robustness_partial_hello_expires_without_extending_on_progress() {
    let (host, attempt, address) = host();
    let mut socket = TcpStream::connect_timeout(&address, WAIT).unwrap();
    write(&mut socket, b"O");
    until(|| {
        host.pump(attempt, None).unwrap();
        host.lock()
            .unwrap()
            .transport
            .as_ref()
            .unwrap()
            .links
            .iter()
            .any(Option::is_some)
    });
    {
        let mut state = host.lock().unwrap();
        for link in state.transport.as_mut().unwrap().links.iter_mut().flatten() {
            link.deadline = Instant::now();
        }
    }
    write(&mut socket, b"MT1");
    assert_eq!(
        host.pump(attempt, None).unwrap(),
        [Event::Failed {
            connection: None,
            error: Error::Timeout
        }]
    );
    assert!(host.lock().unwrap().peers.iter().all(Option::is_none));
    assert_eq!(host.phase(), Ok(Phase::Lobby));
}

/// A simulated second per pass: these tests never wait out the real limit.
const SECOND: Duration = Duration::from_secs(1);

/// Advance the clock one second and let loopback delivery happen.
fn tick(now: &mut Instant) -> Instant {
    *now += SECOND;
    thread::sleep(Duration::from_millis(1));
    *now
}

#[derive(Clone, Copy, Debug)]
enum Peer {
    /// Reads and answers, as an idle, paused or minimized game does.
    Reading,
    /// Only flushes: building its world, validating content or taking over.
    Busy,
    /// Not running at all.
    Stalled,
}

fn step(owner: &Owner, attempt: Attempt, peer: Peer, now: Instant) {
    match peer {
        Peer::Reading => {
            let events = owner.pump_at(attempt, None, now).unwrap();
            assert!(events.is_empty(), "{events:?}");
        }
        Peer::Busy => owner.flush_at(attempt, now).unwrap(),
        Peer::Stalled => {}
    }
}

/// Pump `observer` alone until it drops its link, returning the seconds taken.
fn seconds_to_drop(
    observer: &Owner,
    attempt: Attempt,
    connection: Connection,
    mut other: impl FnMut(),
) -> u64 {
    let mut now = Instant::now();
    for second in 1..=2 * SILENCE_LIMIT.as_secs() {
        other();
        let events = observer.pump_at(attempt, None, tick(&mut now)).unwrap();
        if !events.is_empty() {
            assert_eq!(
                events,
                [Event::Failed {
                    connection: Some(connection),
                    error: Error::Timeout,
                }]
            );
            return second;
        }
    }
    panic!("a silent peer was never dropped");
}

#[test]
fn a_silent_but_connected_peer_is_dropped_after_the_limit() {
    // Either end may be the silent one.
    let (host, ha, hp, _client, _, _) = pair();
    let seconds = seconds_to_drop(&host, ha, hp, || {});
    assert!(seconds.abs_diff(SILENCE_LIMIT.as_secs()) <= 1, "{seconds}");
    let (_host, _, _, client, ca, cp) = pair();
    let seconds = seconds_to_drop(&client, ca, cp, || {});
    assert!(seconds.abs_diff(SILENCE_LIMIT.as_secs()) <= 1, "{seconds}");
}

#[test]
fn a_deaf_peer_that_only_talks_is_dropped() {
    let (host, ha, address) = host();
    let mut raw = TcpStream::connect(address).unwrap();
    write(
        &mut raw,
        &codec::encode(&Frame {
            session: [0; 16],
            sequence: 0,
            message: Message::Hello,
        })
        .unwrap(),
    );
    let mut connection = None;
    until(|| {
        connection = connected(host.pump(ha, None).unwrap());
        connection.is_some()
    });
    // It keeps asking but never reads, so it never answers. It holds a lobby
    // row, so the silence limit (not its join deadline) is what ends it.
    host.claim(connection.unwrap()).unwrap();
    let mut sequence = 0;
    let seconds = seconds_to_drop(&host, ha, connection.unwrap(), || {
        write(&mut raw, &wire(Message::Ping, sequence));
        sequence += 1;
    });
    assert!(seconds.abs_diff(SILENCE_LIMIT.as_secs()) <= 1, "{seconds}");
}

#[test]
fn idle_busy_and_stalled_peers_are_never_dropped() {
    let (host, ha, hp, client, ca, cp) = pair();
    let mut now = Instant::now();
    let long = 5 * SILENCE_LIMIT.as_secs();
    for (host_does, client_does) in [
        (Peer::Reading, Peer::Reading),
        (Peer::Reading, Peer::Busy),
        (Peer::Busy, Peer::Reading),
        (Peer::Busy, Peer::Busy),
    ] {
        for _ in 0..long {
            let now = tick(&mut now);
            step(&host, ha, host_does, now);
            step(&client, ca, client_does, now);
        }
    }
    // Both computers asleep for a long while, then back.
    now += 10 * SILENCE_LIMIT;
    // One end stops for a while, short of the limit, and returns.
    for (host_does, client_does) in [
        (Peer::Reading, Peer::Stalled),
        (Peer::Stalled, Peer::Reading),
    ] {
        // The woken end needs a few passes to drain what piled up before it can
        // answer, and only answers to a ping count, so leave room for that.
        for _ in 0..SILENCE_LIMIT.as_secs() - 15 {
            let now = tick(&mut now);
            step(&host, ha, host_does, now);
            step(&client, ca, client_does, now);
        }
        for _ in 0..10 {
            let now = tick(&mut now);
            step(&host, ha, Peer::Reading, now);
            step(&client, ca, Peer::Reading, now);
        }
    }
    // An observer that runs only rarely does not count the gaps against others.
    for _ in 0..10 {
        now += 10 * SILENCE_LIMIT;
        step(&host, ha, Peer::Reading, now);
    }
    assert!(host.silence(hp.slot) < SILENCE_LIMIT);
    assert!(client.silence(cp.slot) < SILENCE_LIMIT);
}

#[test]
fn waiting_peer_reports_silence_past_delay_and_clears_when_peer_answers() {
    let (host, ha, hp, client, ca, _cp) = pair();
    let mut now = Instant::now();
    // Healthy exchange stays below the waiting notice threshold.
    for _ in 0..SILENCE_NOTICE_DELAY.as_secs() + 2 {
        let now = tick(&mut now);
        step(&host, ha, Peer::Reading, now);
        step(&client, ca, Peer::Reading, now);
        assert_eq!(host.waiting_peer(ha), None);
    }
    // Let pongs still in flight on the real sockets land. Pumping at an
    // unchanged `now` adds no silence, so only the answers count.
    for _ in 0..50 {
        step(&host, ha, Peer::Reading, now);
        step(&client, ca, Peer::Reading, now);
        thread::sleep(Duration::from_millis(2));
    }
    // Client freezes. The notice must track the link's own silence: never
    // before the delay, always once it, however late socket delivery was.
    let mut reported = false;
    for second in 1..=SILENCE_NOTICE_DELAY.as_secs() + 2 {
        let now = tick(&mut now);
        step(&host, ha, Peer::Reading, now);
        let silence = host.silence(hp.slot);
        let waiting = host.waiting_peer(ha);
        if silence < SILENCE_NOTICE_DELAY {
            assert_eq!(waiting, None, "too early at {second}s, silence {silence:?}");
        } else {
            assert_eq!(waiting, Some(hp.slot), "expected at {second}s");
            reported = true;
        }
    }
    assert!(reported, "silence never reached the notice delay");
    // Once the peer answers again, the waiting state clears.
    for _ in 0..3 {
        let now = tick(&mut now);
        step(&host, ha, Peer::Reading, now);
        step(&client, ca, Peer::Reading, now);
    }
    assert_eq!(host.waiting_peer(ha), None);
}

#[test]
fn authority_sends_dropped_before_closing_a_silent_client_but_client_does_not() {
    // Authority drops silent client: client reads Dropped before EOF.
    let (host, ha, hp, client, ca, cp) = pair();
    let seconds = seconds_to_drop(&host, ha, hp, || {});
    assert!(seconds.abs_diff(SILENCE_LIMIT.as_secs()) <= 1, "{seconds}");
    let mut saw_dropped = false;
    let mut saw_failed = false;
    until(|| {
        for event in client.pump(ca, None).unwrap() {
            match event {
                Event::Message {
                    connection,
                    message,
                } if connection == cp && *message == Message::Dropped => {
                    assert!(!saw_failed, "Dropped must arrive before link failure");
                    saw_dropped = true;
                }
                Event::Failed {
                    connection: Some(connection),
                    ..
                } if connection == cp => {
                    saw_failed = true;
                }
                _ => (),
            }
        }
        saw_failed
    });
    assert!(saw_dropped, "authority did not send Dropped before closing");

    // Client drops silent host: host must NOT receive Dropped.
    let (host, ha, hp, client, ca, cp) = pair();
    let seconds = seconds_to_drop(&client, ca, cp, || {});
    assert!(seconds.abs_diff(SILENCE_LIMIT.as_secs()) <= 1, "{seconds}");
    let mut host_failed = false;
    until(|| {
        for event in host.pump(ha, None).unwrap() {
            match event {
                Event::Message { message, .. } if *message == Message::Dropped => {
                    panic!("client must not send Dropped to authority");
                }
                Event::Failed {
                    connection: Some(connection),
                    ..
                } if connection == hp => {
                    host_failed = true;
                }
                _ => (),
            }
        }
        host_failed
    });
}

#[test]
fn trailing_gameplay_frame_behind_final_snapshot_chunk_waits_for_world_binding() {
    let (host, ha, hp, client, ca, cp) = pair();
    host.begin_start(ha).unwrap();
    let hb = host.bind_world(ha, 1).unwrap();
    host.send_reliable(
        hp,
        Message::SnapshotChunk(super::super::snapshot_transfer::Chunk {
            index: 0,
            last: true,
            data: vec![1, 2, 3],
        }),
    )
    .unwrap();
    host.send_reliable(hp, Message::CommandDeadline { after: 0, tick: 50 })
        .unwrap();
    host.pump(ha, Some(hb)).unwrap();

    let mut saw_chunk = false;
    until(|| {
        for event in client.pump(ca, None).unwrap() {
            match event {
                Event::Message {
                    connection,
                    message,
                } if connection == cp
                    && matches!(
                        *message,
                        Message::SnapshotChunk(super::super::snapshot_transfer::Chunk {
                            last: true,
                            ..
                        })
                    ) =>
                {
                    saw_chunk = true;
                }
                Event::Failed { error, .. } => {
                    panic!("trailing gameplay frame failed before bind_world: {error:?}");
                }
                _ => (),
            }
        }
        saw_chunk
    });

    client.begin_start(ca).unwrap();
    let cb = client.bind_world(ca, 2).unwrap();
    let mut saw_deadline = false;
    until(|| {
        for event in client.pump(ca, Some(cb)).unwrap() {
            if let Event::Message {
                connection,
                message,
            } = event
                && connection == cp
                && matches!(*message, Message::CommandDeadline { after: 0, tick: 50 })
            {
                saw_deadline = true;
            }
        }
        saw_deadline
    });
}

#[test]
fn a_pong_that_answers_no_ping_does_not_reset_silence() {
    let (host, ha, hp, client, ca, cp) = pair();
    let start = Instant::now();
    // Half a second on: the host has heard nothing, and has sent no Ping yet.
    let early = start + Duration::from_millis(500);
    host.pump_at(ha, None, early).unwrap();
    let silent_for = host.silence(hp.slot);
    assert!(silent_for >= Duration::from_millis(400), "{silent_for:?}");
    // A burst of unasked Pongs proves nothing: the silence stands.
    for _ in 0..8 {
        client.send_reliable(cp, Message::Pong).unwrap();
    }
    client.flush(ca).unwrap();
    for _ in 0..50 {
        host.pump_at(ha, None, early).unwrap();
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(host.silence(hp.slot), silent_for);
    // A second later the host pings; the client's answer does count.
    let later = start + Duration::from_millis(1500);
    host.pump_at(ha, None, later).unwrap();
    until(|| {
        client.pump_at(ca, None, later).unwrap();
        host.pump_at(ha, None, later).unwrap();
        host.silence(hp.slot) == Duration::ZERO
    });
}

#[test]
fn an_answer_is_counted_once_per_ping() {
    let (host, ha, hp, client, ca, cp) = pair();
    let start = Instant::now();
    // The host's first Ping goes out once a second has passed.
    let now = start + Duration::from_millis(1100);
    host.pump_at(ha, None, now).unwrap();
    // One Ping is waiting, so one Pong counts and the rest do not.
    for _ in 0..4 {
        client.send_reliable(cp, Message::Pong).unwrap();
    }
    client.flush(ca).unwrap();
    for _ in 0..50 {
        host.pump_at(ha, None, now).unwrap();
        thread::sleep(Duration::from_millis(2));
    }
    let transport_pings = host.lock().unwrap().transport.as_ref().unwrap().links
        [usize::from(hp.slot)]
    .as_ref()
    .unwrap()
    .pings;
    assert_eq!(transport_pings, 0);
    assert_eq!(host.silence(hp.slot), Duration::ZERO);
}

#[test]
fn the_ping_credit_never_grows_without_bound() {
    let mut link = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        Link::new(socket, Admission::Hello).unwrap()
    };
    let now = Instant::now();
    for _ in 0..100 {
        link.keepalive([7; 16], Message::Ping, now).unwrap();
    }
    assert_eq!(link.pings, MAX_PING_CREDIT);
    link.silence = Duration::from_secs(9);
    for _ in 0..usize::from(MAX_PING_CREDIT) {
        link.answered();
    }
    assert_eq!(link.silence, Duration::ZERO);
    link.silence = Duration::from_secs(9);
    link.answered();
    assert_eq!(link.silence, Duration::from_secs(9));
}

#[test]
fn reconnect_limiter_turns_a_failing_address_away_without_locking_out_others() {
    let mut limiter = ReconnectLimiter::default();
    let start = Instant::now();
    let stranger = Some(IpAddr::from([203, 0, 113, 9]));
    let player = Some(IpAddr::from([198, 51, 100, 2]));
    for _ in 0..RECONNECT_FAILURE_LIMIT {
        assert!(limiter.allowed(2, stranger, start));
        limiter.failed(2, stranger, start);
    }
    assert!(!limiter.allowed(2, stranger, start));
    // The seat's real player, from their own address, is not locked out, and
    // the stranger still has other seats' budgets untouched.
    assert!(limiter.allowed(2, player, start));
    assert!(limiter.allowed(3, stranger, start));
    // A spent window is forgotten.
    assert!(limiter.allowed(2, stranger, start + RECONNECT_FAILURE_WINDOW));
}

#[test]
fn reconnect_limiter_forgets_the_oldest_records_when_full() {
    let mut limiter = ReconnectLimiter::default();
    let start = Instant::now();
    for index in 0..(MAX_RECONNECT_RECORDS as u8 + 20) {
        limiter.failed(1, Some(IpAddr::from([10, 0, 0, index])), start);
    }
    assert_eq!(limiter.records.len(), MAX_RECONNECT_RECORDS);
}

#[test]
fn constant_time_comparison_matches_ordinary_equality() {
    let token = [0x5a; 16];
    assert!(constant_time_eq(&token, &token));
    for index in 0..16 {
        let mut other = token;
        other[index] ^= 1;
        assert!(!constant_time_eq(&token, &other));
    }
}

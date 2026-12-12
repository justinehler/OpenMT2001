//! Synthetic wire inputs only: bounded mutation coverage below command consumers.
use super::*;
use codec::{HEADER, MAX_FRAME};

pub(super) struct Random(u64);
impl Random {
    pub(super) fn new(seed: u64) -> Self {
        Self(seed)
    }
    pub(super) fn next(&mut self) -> usize {
        // Explicit wrapping makes this identical in debug and release builds.
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 as usize
    }
}

fn corpus() -> Vec<Frame> {
    let content = Content {
        level: 300001,
        parameter_bits: 10000f32.to_bits(),
        difficulty: 2,
        map_checksum: u32::MAX,
        fingerprint: [255; 32],
    };
    let snapshot = lobby::Snapshot::host(
        lobby::Settings {
            name: b"Wire test".to_vec(),
            level: content.level,
            parameter_bits: content.parameter_bits,
            difficulty: content.difficulty,
            map: b"test.lua".to_vec(),
            map_checksum: content.map_checksum,
            release: crate::executable::release::Release::V1_4,
        },
        b"Host".to_vec(),
        9,
    )
    .unwrap();
    let mut two_row_snapshot = snapshot.clone();
    two_row_snapshot
        .request(
            1,
            lobby::Request::Join {
                name: b"Guest 1".to_vec(),
                token: 1,
                release: crate::executable::release::Release::V1_4,
            },
        )
        .unwrap();
    let player_snap_header = snapshot_transfer::SnapshotHeader {
        slot: 1,
        authority: 0,
        tick: 120,
        next_commit: 42,
        deadline: 125,
        next_request: 7,
        total_bytes: 4096,
        sha256: [0xAB; 32],
        lobby: two_row_snapshot.clone(),
        owners: vec![Some(0), Some(1)],
    };
    let spectator_snap_header = snapshot_transfer::SnapshotHeader {
        slot: SLOTS as u8,
        authority: 0,
        tick: 200,
        next_commit: 99,
        deadline: 225,
        next_request: 0,
        total_bytes: 0,
        sha256: snapshot_transfer::sha256(&[]),
        lobby: two_row_snapshot,
        owners: vec![Some(0), Some(1)],
    };
    let messages = vec![
        Message::Hello,
        Message::Probe,
        Message::Welcome { slot: 5 },
        Message::Roster {
            content,
            rows: std::array::from_fn(|i| snapshot.rows[i].player.clone()),
        },
        Message::Lobby(snapshot),
        Message::LobbyRequest(lobby::Request::Join {
            name: vec![255; 31],
            token: 8,
            release: crate::executable::release::Release::V1_4,
        }),
        Message::LobbyRequest(lobby::Request::Edit {
            token: 8,
            ready: true,
        }),
        Message::LobbyRequest(lobby::Request::Character { direction: -1 }),
        Message::LobbyRequest(lobby::Request::ToggleReady),
        Message::LobbyRequest(lobby::Request::Name {
            name: vec![255; 31],
        }),
        Message::LobbyDenied,
        Message::LobbyRemoved,
        Message::Start(Start {
            content,
            seed: u32::MAX,
        }),
        Message::StartReady {
            content,
            standby_port: u16::MAX,
        },
        Message::StartCommit,
        Message::Ping,
        Message::Pong,
        Message::Dropped,
        Message::StartFailure,
        Message::Directory {
            entries: vec![
                (1, 0, "127.0.0.1:1234".parse().unwrap()),
                (5, u64::MAX, "[::1]:65535".parse().unwrap()),
            ],
        },
        Message::Resume {
            slot: 5,
            next_enqueued: u64::MAX,
            deadline: u32::MAX,
        },
        Message::ResumeTail { from: u64::MAX },
        Message::ResumeVerdict { follow: true },
        Message::Authority {
            slot: 5,
            deadline: u32::MAX,
        },
        Message::ResumeRejected { ahead: true },
        Message::Chat(chat::Packet {
            sender: u32::MAX,
            recipients: 63,
            text: vec![255; 255],
        }),
        Message::Chat(chat::Packet {
            sender: 0,
            recipients: 0,
            text: vec![],
        }),
        Message::MapRequest(vec![255; map_transfer::MAX_NAME]),
        Message::MapChunk(map_transfer::Chunk {
            name: vec![255; map_transfer::MAX_NAME],
            data: vec![255; map_transfer::CHUNK],
            last: false,
        }),
        Message::MapChunk(map_transfer::Chunk {
            name: b"test.lua".to_vec(),
            data: vec![],
            last: true,
        }),
        Message::ReconnectToken {
            slot: 5,
            token: [0x5A; 16],
        },
        Message::ReconnectRequest {
            slot: 5,
            token: [0x5A; 16],
            name: b"ReconnectPlayer".to_vec(),
        },
        Message::ReconnectRejected {
            reason: snapshot_transfer::RejectReason::InvalidToken,
        },
        Message::ReconnectRejected {
            reason: snapshot_transfer::RejectReason::SpectatorsFull,
        },
        Message::ReconnectRejected {
            reason: snapshot_transfer::RejectReason::WrongPassword,
        },
        Message::AuthChallenge { nonce: [0x3C; 16] },
        Message::AuthResponse { digest: [0x7E; 32] },
        Message::SpectatorHello {
            name: b"Watcher".to_vec(),
            release: crate::executable::release::Release::V1_4,
        },
        Message::SpectatorWelcome {
            slot: SLOTS as u8,
            playing: true,
        },
        Message::ReconnectSnapshot(Box::new(player_snap_header)),
        Message::ReconnectSnapshot(Box::new(spectator_snap_header)),
        Message::SnapshotChunk(snapshot_transfer::Chunk {
            index: 0,
            data: vec![0xA5; snapshot_transfer::CHUNK],
            last: false,
        }),
        Message::SnapshotChunk(snapshot_transfer::Chunk {
            index: 1,
            data: vec![],
            last: true,
        }),
    ];
    messages
        .into_iter()
        .map(|message| Frame {
            session: if matches!(
                message,
                Message::Hello | Message::Probe | Message::SpectatorHello { .. }
            ) {
                [0; 16]
            } else {
                [7; 16]
            },
            sequence: 0,
            message,
        })
        .collect()
}

fn check(bytes: &[u8]) {
    let decoded = codec::decode(bytes);
    if let Ok(frame) = &decoded {
        // Re-encoding any admitted input must be bounded and preserve its meaning.
        let encoded = codec::encode(frame).unwrap();
        assert!(encoded.len() <= MAX_FRAME);
        assert_eq!(codec::decode(&encoded).unwrap(), *frame);
    }
    let mut decoder = codec::Decoder::new([7; 16]).unwrap();
    let result = decoder.decode(bytes);
    if result.is_err() {
        let valid = codec::encode(&Frame {
            session: [7; 16],
            sequence: 0,
            message: Message::LobbyDenied,
        })
        .unwrap();
        assert!(
            decoder.decode(&valid).is_ok(),
            "rejection consumed sequence: {decoded:?}"
        );
    }
}

#[test]
fn wire_robustness_all_prefixes_lengths_and_trailing_bytes() {
    for frame in corpus() {
        let bytes = codec::encode(&frame).unwrap();
        assert_eq!(codec::decode(&bytes).unwrap(), frame);
        for end in 0..bytes.len() {
            assert!(
                codec::decode(&bytes[..end]).is_err(),
                "accepted prefix {end}"
            );
        }
        for length in [
            0,
            1,
            (MAX_FRAME - HEADER) as u32,
            (MAX_FRAME - HEADER + 1) as u32,
            u32::MAX,
        ] {
            let mut changed = bytes.clone();
            changed[8..12].copy_from_slice(&length.to_le_bytes());
            if length as usize != bytes.len() - HEADER {
                assert!(codec::decode(&changed).is_err());
            }
            check(&changed);
        }
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(codec::decode(&extra).is_err());
    }
    check(&vec![0; MAX_FRAME + 1]);
}

#[test]
fn wire_robustness_fixed_seed_mutations_cover_nested_decoders() {
    let corpus: Vec<_> = corpus()
        .iter()
        .map(|frame| codec::encode(frame).unwrap())
        .collect();
    let mut random = Random::new(0x6f6d_7431_badc_0ffe);
    for iteration in 0..8192 {
        let mut bytes = corpus[random.next() % corpus.len()].clone();
        match iteration % 5 {
            0 => {
                let at = random.next() % bytes.len();
                bytes[at] = random.next() as u8;
            }
            1 => {
                let length = random.next() % (bytes.len() + 1);
                bytes.truncate(length);
            }
            2 => {
                for _ in 0..8 {
                    let at = random.next() % bytes.len();
                    bytes[at] = random.next() as u8;
                }
            }
            3 => {
                let length = random.next() % (MAX_FRAME - HEADER + 1);
                bytes.resize(HEADER + length, 0);
                bytes[8..12].copy_from_slice(&(length as u32).to_le_bytes());
                for byte in &mut bytes[HEADER..] {
                    *byte = random.next() as u8;
                }
            }
            _ => {
                bytes[6..8].copy_from_slice(&((random.next() % 44) as u16).to_le_bytes());
            }
        }
        check(&bytes);
    }
}

#[test]
fn wire_robustness_wrong_direction_cannot_consume_sequence_or_change_world() {
    for authority in [false, true] {
        for message in [
            Message::LobbyRequest(lobby::Request::ToggleReady),
            Message::LobbyDenied,
            Message::Dropped,
            Message::MapRequest(b"test.lua".to_vec()),
            Message::MapChunk(map_transfer::Chunk {
                name: b"test.lua".to_vec(),
                data: vec![1],
                last: true,
            }),
            Message::Authority {
                slot: 1,
                deadline: u32::MAX,
            },
            Message::ResumeRejected { ahead: true },
            Message::ReconnectToken {
                slot: 1,
                token: [0x11; 16],
            },
            Message::SnapshotChunk(snapshot_transfer::Chunk {
                index: 0,
                data: vec![1, 2, 3],
                last: true,
            }),
        ] {
            let owner = Owner::new().unwrap();
            let attempt = owner.begin().unwrap();
            owner.opened(attempt, [7; 16]).unwrap();
            let peer = owner.adopt(attempt, 1, authority).unwrap();
            let playing = matches!(
                message,
                Message::Authority { .. } | Message::ResumeRejected { .. }
            );
            let binding = if playing {
                owner.begin_start(attempt).unwrap();
                Some(owner.bind_world(attempt, 99).unwrap())
            } else {
                None
            };
            let request = matches!(message, Message::LobbyRequest(_) | Message::MapRequest(_));
            let wire = codec::encode(&Frame {
                session: [7; 16],
                sequence: 0,
                message: message.clone(),
            })
            .unwrap();
            let result = owner.receive(peer, binding, &wire);
            if authority == request {
                assert_eq!(result, Err(Error::Peer));
                let chat = codec::encode(&Frame {
                    session: [7; 16],
                    sequence: 0,
                    message: Message::Chat(chat::Packet {
                        sender: 0,
                        recipients: 0,
                        text: vec![],
                    }),
                })
                .unwrap();
                owner.receive(peer, binding, &chat).unwrap();
            } else {
                assert_eq!(result, Ok(message));
            }
            assert_eq!(
                owner.phase().unwrap(),
                if playing {
                    Phase::Playing
                } else {
                    Phase::Lobby
                }
            );
            if let Some(binding) = binding {
                owner.validate_binding(binding).unwrap();
            }
        }
    }
}

#[test]
fn wire_robustness_nested_lengths_counts_and_booleans_fail_closed() {
    for frame in corpus() {
        let mut bytes = codec::encode(&frame).unwrap();
        match frame.message {
            Message::Directory { .. } => {
                bytes[HEADER] = 255;
                assert_eq!(codec::decode(&bytes), Err(Error::Oversized));
            }
            Message::MapChunk(ref chunk) => {
                let boolean = HEADER + 1 + chunk.name.len();
                for value in 2..=255 {
                    bytes[boolean] = value;
                    assert!(codec::decode(&bytes).is_err());
                }
                bytes[boolean] = 0;
                bytes[boolean + 1..boolean + 3].copy_from_slice(&u16::MAX.to_le_bytes());
                assert_eq!(codec::decode(&bytes), Err(Error::Truncated));
            }
            Message::Chat(_) => {
                for mask in 64..=255 {
                    bytes[HEADER + 4] = mask;
                    assert_eq!(codec::decode(&bytes), Err(Error::Content));
                }
            }
            Message::ReconnectRejected { .. } => {
                for code in 7..=255 {
                    bytes[HEADER] = code;
                    assert_eq!(codec::decode(&bytes), Err(Error::Row));
                }
            }
            Message::AuthChallenge { .. } => {
                let mut zero_nonce = bytes.clone();
                zero_nonce[HEADER..HEADER + 16].fill(0);
                assert_eq!(codec::decode(&zero_nonce), Err(Error::Content));
            }
            Message::SpectatorWelcome { .. } => {
                for bad_slot in [0, 1, 5, TOTAL_PEERS as u8, 255] {
                    let mut mutated = bytes.clone();
                    mutated[HEADER] = bad_slot;
                    assert_eq!(codec::decode(&mutated), Err(Error::Peer));
                }
                for bad_bool in 2..=255 {
                    bytes[HEADER + 1] = bad_bool;
                    assert_eq!(codec::decode(&bytes), Err(Error::Row));
                }
            }
            Message::SnapshotChunk(_) => {
                for value in 2..=255 {
                    bytes[HEADER + 4] = value;
                    assert_eq!(codec::decode(&bytes), Err(Error::Row));
                }
                bytes[HEADER + 4] = 0;
                bytes[HEADER + 5..HEADER + 7].copy_from_slice(&u16::MAX.to_le_bytes());
                assert_eq!(codec::decode(&bytes), Err(Error::Truncated));
            }
            Message::ReconnectToken { .. } => {
                let mut zero_token = bytes.clone();
                zero_token[HEADER + 1..HEADER + 17].fill(0);
                assert_eq!(codec::decode(&zero_token), Err(Error::Content));
                let mut bad_slot = bytes.clone();
                bad_slot[HEADER] = 0;
                assert_eq!(codec::decode(&bad_slot), Err(Error::Peer));
            }
            _ => (),
        }
    }
}

#[test]
fn wire_robustness_spectator_cannot_inject_any_gameplay_or_lobby_message() {
    let owner = Owner::new().unwrap();
    let attempt = owner.begin().unwrap();
    owner.opened(attempt, [7; 16]).unwrap();
    owner.begin_start(attempt).unwrap();
    let binding = owner.bind_world(attempt, 99).unwrap();
    let spectator = owner
        .lock()
        .unwrap()
        .adopt_spectator(attempt, SLOTS as u8)
        .unwrap();
    assert!(spectator.is_spectator());

    let forbidden = [
        Message::CommandRequest(commands::Request::transfer(
            0,
            Transfer {
                category: 1,
                owner: 1,
                amount: 100,
                due: 0,
            },
        )),
        Message::PlayerMessage({
            let mut packet = [0u8; 48];
            packet[4..8].copy_from_slice(&0x22u32.to_le_bytes());
            packet[0x14] = 0;
            packet[0x15] = 0xff;
            packet
        }),
        Message::Barrier {
            sender: 0,
            complete: 1,
        },
        Message::Chat(chat::Packet {
            sender: 0,
            recipients: 0,
            text: b"hi".to_vec(),
        }),
    ];
    for message in forbidden {
        let wire = codec::encode(&Frame {
            session: [7; 16],
            sequence: 0,
            message,
        })
        .unwrap();
        assert_eq!(
            owner.receive(spectator, Some(binding), &wire),
            Err(Error::Peer)
        );
    }
    // Rejections did not consume sequence 0: keepalive Ping still succeeds.
    let ping = codec::encode(&Frame {
        session: [7; 16],
        sequence: 0,
        message: Message::Ping,
    })
    .unwrap();
    assert_eq!(
        owner.receive(spectator, Some(binding), &ping),
        Ok(Message::Ping)
    );
}

#[test]
fn password_auth_wire_frames_round_trip_and_reject_invalid_envelopes() {
    let nonce = [0x42; 16];
    let digest = transport::auth_digest(nonce, b"super-secret");
    assert_ne!(digest, transport::auth_digest([0x43; 16], b"super-secret"));
    assert_ne!(digest, transport::auth_digest(nonce, b"wrong-secret"));
    assert_eq!(digest, transport::auth_digest(nonce, b"super-secret"));

    let challenge = Frame {
        session: [9; 16],
        sequence: 0,
        message: Message::AuthChallenge { nonce },
    };
    let challenge_bytes = codec::encode(&challenge).unwrap();
    assert_eq!(
        u16::from_le_bytes(challenge_bytes[6..8].try_into().unwrap()),
        41
    );
    assert_eq!(codec::decode(&challenge_bytes).unwrap(), challenge);

    let response = Frame {
        session: [9; 16],
        sequence: 0,
        message: Message::AuthResponse { digest },
    };
    let response_bytes = codec::encode(&response).unwrap();
    assert_eq!(
        u16::from_le_bytes(response_bytes[6..8].try_into().unwrap()),
        42
    );
    assert_eq!(codec::decode(&response_bytes).unwrap(), response);

    let rejected = Frame {
        session: [9; 16],
        sequence: 0,
        message: Message::ReconnectRejected {
            reason: snapshot_transfer::RejectReason::WrongPassword,
        },
    };
    let rejected_bytes = codec::encode(&rejected).unwrap();
    assert_eq!(rejected_bytes[HEADER], 6);
    assert_eq!(codec::decode(&rejected_bytes).unwrap(), rejected);

    // Admission frames must use nonzero session and sequence zero, and are
    // rejected by the application Decoder.
    let mut decoder = codec::Decoder::new([9; 16]).unwrap();
    assert_eq!(decoder.decode(&challenge_bytes), Err(Error::Tag));
    assert_eq!(decoder.decode(&response_bytes), Err(Error::Tag));
    assert_eq!(
        codec::encode(&Frame {
            session: [0; 16],
            sequence: 0,
            message: Message::AuthChallenge { nonce },
        }),
        Err(Error::Session)
    );
    assert_eq!(
        codec::encode(&Frame {
            session: [9; 16],
            sequence: 1,
            message: Message::AuthResponse { digest },
        }),
        Err(Error::Sequence)
    );
    assert_eq!(
        codec::encode(&Frame {
            session: [9; 16],
            sequence: 0,
            message: Message::AuthChallenge { nonce: [0; 16] },
        }),
        Err(Error::Content)
    );
}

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
    ];
    messages
        .into_iter()
        .map(|message| Frame {
            session: if matches!(message, Message::Hello | Message::Probe) {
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
                bytes[6..8].copy_from_slice(&((random.next() % 36) as u16).to_le_bytes());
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
            _ => (),
        }
    }
}

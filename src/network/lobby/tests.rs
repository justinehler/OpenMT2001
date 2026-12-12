use super::*;
pub(crate) fn settings() -> Settings {
    Settings {
        name: b"Actual session".to_vec(),
        level: 300001,
        parameter_bits: 2000f32.to_bits(),
        difficulty: 1,
        map: b"default".to_vec(),
        map_checksum: 0x12345678,
        release: crate::executable::release::Release::V1_4,
    }
}
pub(crate) fn names() -> [Vec<u8>; 10] {
    std::array::from_fn(|i| format!("Character {i}").into_bytes())
}
fn host() -> Snapshot {
    Snapshot::host(settings(), b"Host".to_vec(), 4).unwrap()
}
#[test]
fn rows_permissions_revisions_and_readiness() {
    let mut lobby = host();
    assert!(!lobby.start_enabled());
    lobby.action(Action::Kind(1), &names()).unwrap();
    lobby.action(Action::Difficulty(1), &names()).unwrap();
    assert_eq!(lobby.rows[1].difficulty, 1);
    assert!(lobby.start_enabled());
    lobby
        .request(
            5,
            Request::Join {
                name: b"Client".to_vec(),
                token: 4,
                release: crate::executable::release::Release::V1_4,
            },
        )
        .unwrap();
    assert_eq!(lobby.local_row(5), Some(2));
    assert_eq!(lobby.rows[0].player.token, 4);
    assert!(!lobby.start_enabled());
    let before = lobby.clone();
    assert!(
        lobby
            .action(
                Action::Character {
                    row: 2,
                    direction: 1
                },
                &names()
            )
            .is_err()
    );
    assert!(lobby.action(Action::Difficulty(2), &names()).is_err());
    assert!(
        lobby
            .client_edit(
                5,
                Action::Character {
                    row: 0,
                    direction: 1
                }
            )
            .is_err()
    );
    assert!(lobby.client_edit(5, Action::Kind(3)).is_err());
    assert!(lobby.client_edit(5, Action::Start).is_err());
    assert!(
        lobby
            .request(
                5,
                Request::Edit {
                    token: 4,
                    ready: true
                }
            )
            .is_err()
    );
    assert_eq!(lobby, before);
    let edit = lobby.client_edit(5, Action::Ready).unwrap();
    lobby.request(5, edit).unwrap();
    assert_eq!(lobby.revision, before.revision + 1);
    assert!(lobby.start_enabled());
    lobby.remove(5).unwrap();
    assert_eq!(lobby.rows[2].player.kind, RowKind::Open);
    assert_eq!(lobby.rows[1].difficulty, 1);
    lobby.action(Action::Kind(1), &names()).unwrap();
    assert_eq!(lobby.rows[1].player.kind, RowKind::Closed);
    assert_eq!(lobby.capacity(), (1, 5));
    assert!(!lobby.start_enabled());
    lobby.action(Action::Kind(1), &names()).unwrap();
    assert_eq!(lobby.rows[1].difficulty, 1);
}
#[test]
fn authority_stays_ready_after_its_ready_action() {
    let mut lobby = host();
    lobby.action(Action::Kind(1), &names()).unwrap();
    for _ in 0..2 {
        lobby.action(Action::Ready, &names()).unwrap();
        assert!(lobby.rows[0].player.ready);
        assert!(lobby.start_enabled());
    }
}
#[test]
fn final_populated_row_checks_and_atomic_validation() {
    let mut lobby = host();
    lobby.action(Action::Kind(5), &names()).unwrap();
    assert!(lobby.start_enabled());
    for field in 0..3 {
        let mut invalid = lobby.clone();
        match field {
            0 => invalid.rows[5].player.ready = false,
            1 => invalid.rows[5].player.name.clear(),
            _ => invalid.rows[5].player.token = -1,
        }
        assert!(!invalid.start_enabled());
    }
    let before = lobby.clone();
    assert!(
        lobby
            .request(
                2,
                Request::Join {
                    name: vec![],
                    token: 0,
                    release: crate::executable::release::Release::V1_4,
                }
            )
            .is_err()
    );
    assert_eq!(lobby, before);
    assert!(lobby.action(Action::Start, &names()).is_err());
    assert_eq!(lobby, before);
}
#[test]
fn lobby_wire_round_trips_and_rejects_bad_rows() {
    use crate::network::{Frame, Message, codec};
    for message in [
        Message::Lobby(host()),
        Message::LobbyRequest(Request::Join {
            name: b"Client".to_vec(),
            token: 2,
            release: crate::executable::release::Release::V1_4,
        }),
        Message::LobbyRequest(Request::Edit {
            token: 3,
            ready: true,
        }),
        Message::LobbyRequest(Request::Character { direction: -1 }),
        Message::LobbyRequest(Request::Character { direction: 1 }),
        Message::LobbyRequest(Request::ToggleReady),
        Message::LobbyRequest(Request::Name {
            name: b"New name".to_vec(),
        }),
        Message::LobbyDenied,
        Message::LobbyRemoved,
    ] {
        let frame = Frame {
            session: [2; 16],
            sequence: 0,
            message,
        };
        assert_eq!(codec::decode(&codec::encode(&frame).unwrap()), Ok(frame));
    }
    let mut lobby = host();
    lobby.rows[1].peer = Some(0);
    assert!(lobby.validate().is_err());
}

#[test]
fn the_release_of_the_host_and_of_the_joiner_cross_the_wire_and_unknown_codes_are_refused() {
    use crate::executable::release::Release;
    use crate::network::{Frame, Message, codec};
    let frame = |message| Frame {
        session: [2; 16],
        sequence: 0,
        message,
    };
    for release in [
        Release::V1_0,
        Release::V1_2,
        Release::V1_3,
        Release::V1_4,
        Release::Unrecognized,
    ] {
        let mut settings = settings();
        settings.release = release;
        let lobby = frame(Message::Lobby(
            Snapshot::host(settings, b"Host".to_vec(), 4).unwrap(),
        ));
        assert_eq!(codec::decode(&codec::encode(&lobby).unwrap()), Ok(lobby));
        let join = frame(Message::LobbyRequest(Request::Join {
            name: b"Client".to_vec(),
            token: 2,
            release,
        }));
        assert_eq!(codec::decode(&codec::encode(&join).unwrap()), Ok(join));
    }
    // The join request is tag 7: subtype 0, token, release code, then the name.
    let mut bytes = codec::encode(&frame(Message::LobbyRequest(Request::Join {
        name: b"Client".to_vec(),
        token: 2,
        release: Release::V1_3,
    })))
    .unwrap();
    assert_eq!(bytes[codec::HEADER..codec::HEADER + 3], [0, 2, 2]);
    bytes[codec::HEADER + 2] = 9;
    assert!(codec::decode(&bytes).is_err());
}

#[test]
fn directional_requests_validate_atomically_and_legacy_edit_bytes_stay_unchanged() {
    use crate::network::{Frame, Message, codec};
    let frame = Frame {
        session: [2; 16],
        sequence: 0,
        message: Message::LobbyRequest(Request::Edit {
            token: 3,
            ready: true,
        }),
    };
    assert_eq!(&codec::encode(&frame).unwrap()[codec::HEADER..], &[1, 3, 1]);
    let mut lobby = host();
    lobby
        .request(
            1,
            Request::Join {
                name: b"Guest".to_vec(),
                token: 1,
                release: crate::executable::release::Release::V1_4,
            },
        )
        .unwrap();
    let before = lobby.clone();
    for direction in [i8::MIN, -2, 0, 2, i8::MAX] {
        let request = Request::Character { direction };
        assert!(request.validate().is_err());
        assert!(lobby.request(1, request.clone()).is_err());
        assert_eq!(lobby, before);
        let mut bytes = codec::encode(&Frame {
            message: Message::LobbyRequest(Request::Character { direction: 1 }),
            ..frame.clone()
        })
        .unwrap();
        bytes[codec::HEADER + 1] = direction as u8;
        assert!(codec::decode(&bytes).is_err());
        assert!(
            codec::encode(&Frame {
                message: Message::LobbyRequest(request),
                ..frame.clone()
            })
            .is_err()
        );
    }
    for request in [Request::Character { direction: 1 }, Request::ToggleReady] {
        assert!(lobby.request(5, request).is_err());
        assert_eq!(lobby, before);
    }
}

#[test]
fn authority_replaces_remote_humans_even_when_ready_and_releases_their_token() {
    for ready in [false, true] {
        let mut lobby = host();
        lobby
            .request(
                5,
                Request::Join {
                    name: b"Guest".to_vec(),
                    token: 0,
                    release: crate::executable::release::Release::V1_4,
                },
            )
            .unwrap();
        lobby.request(5, Request::Edit { token: 0, ready }).unwrap();
        let before = lobby.clone();
        assert!(lobby.action(Action::Kind(0), &names()).is_err());
        assert!(lobby.client_edit(5, Action::Kind(1)).is_err());
        assert_eq!(lobby, before);
        lobby.action(Action::Kind(1), &names()).unwrap();
        assert_eq!(lobby.revision, before.revision + 1);
        assert_eq!(lobby.rows[1].peer, None);
        assert_eq!(
            lobby.rows[1].player,
            Row {
                kind: RowKind::Ai,
                token: 0,
                ready: true,
                name: names()[0].clone()
            }
        );
        assert!(lobby.start_enabled());
        assert!(
            lobby
                .request(
                    5,
                    Request::Edit {
                        token: 2,
                        ready: false
                    }
                )
                .is_err()
        );
        lobby
            .request(
                5,
                Request::Join {
                    name: b"Guest again".to_vec(),
                    token: 0,
                    release: crate::executable::release::Release::V1_4,
                },
            )
            .unwrap();
        assert_eq!(lobby.local_row(5), Some(2));
        assert_eq!(lobby.rows[1].player.kind, RowKind::Ai);
        assert_eq!(lobby.rows[2].player.token, 1);
    }
}

#[test]
fn name_requests_only_change_the_senders_row_and_reject_invalid_names_atomically() {
    let mut lobby = host();
    lobby.action(Action::Kind(1), &names()).unwrap();
    lobby
        .request(
            4,
            Request::Join {
                name: b"Guest".to_vec(),
                token: 2,
                release: crate::executable::release::Release::V1_4,
            },
        )
        .unwrap();
    assert_eq!(lobby.local_row(4), Some(2));
    let before = lobby.clone();
    for name in [
        vec![b'x'; 32],
        b"bad\nname".to_vec(),
        vec![0],
        vec![127],
        vec![0x81],
        vec![0x8d],
        vec![0x8f],
        vec![0x90],
        vec![0x9d],
    ] {
        assert!(lobby.request(4, Request::Name { name }).is_err());
        assert_eq!(lobby, before);
    }
    assert!(
        lobby
            .request(
                5,
                Request::Name {
                    name: b"Other row".to_vec()
                }
            )
            .is_err()
    );
    assert_eq!(lobby, before);
    lobby
        .request(
            4,
            Request::Name {
                name: b"Caf\xe9 \x80".to_vec(),
            },
        )
        .unwrap();
    for row in [0, 1, 3, 4, 5] {
        assert_eq!(lobby.rows[row], before.rows[row]);
    }
    assert_eq!(lobby.rows[2].peer, Some(4));
    assert_eq!(lobby.rows[2].player.token, before.rows[2].player.token);
    assert_eq!(lobby.rows[2].player.ready, before.rows[2].player.ready);
    lobby.remove(4).unwrap();
    let removed = lobby.clone();
    assert!(
        lobby
            .request(
                4,
                Request::Name {
                    name: b"Late".to_vec()
                }
            )
            .is_err()
    );
    assert_eq!(lobby, removed);
}

#[test]
fn empty_owned_names_round_trip_but_block_start_until_replaced() {
    use crate::network::{Frame, Message, codec};
    let mut lobby = host();
    lobby
        .request(
            4,
            Request::Join {
                name: b"Guest".to_vec(),
                token: 2,
                release: crate::executable::release::Release::V1_4,
            },
        )
        .unwrap();
    lobby.request(4, Request::ToggleReady).unwrap();
    assert!(lobby.start_enabled());
    for peer in [0, 4] {
        let row = lobby.local_row(peer).unwrap();
        let before = lobby.clone();
        let request = Request::Name { name: vec![] };
        let frame = Frame {
            session: [7; 16],
            sequence: 0,
            message: Message::LobbyRequest(request.clone()),
        };
        assert_eq!(
            codec::decode(&codec::encode(&frame).unwrap()).unwrap(),
            frame
        );
        lobby.request(peer, request).unwrap();
        assert!(lobby.rows[row].player.name.is_empty());
        assert!(lobby.validate().is_ok());
        let frame = Frame {
            session: [7; 16],
            sequence: 1,
            message: Message::Lobby(lobby.clone()),
        };
        assert_eq!(
            codec::decode(&codec::encode(&frame).unwrap()).unwrap(),
            frame
        );
        assert!(!lobby.start_enabled());
        assert!(lobby.action(Action::Start, &names()).is_err());
        // Bad peer edits remain atomic after the row has become empty.
        let empty = lobby.clone();
        for name in [vec![b'x'; 32], vec![0], vec![31], vec![127], vec![0x81]] {
            assert!(lobby.request(peer, Request::Name { name }).is_err());
            assert_eq!(lobby, empty);
            let mut invalid = lobby.clone();
            invalid.rows[row].player.name = vec![0];
            assert!(invalid.validate().is_err());
        }
        lobby
            .request(
                peer,
                Request::Name {
                    name: before.rows[row].player.name.clone(),
                },
            )
            .unwrap();
        assert!(lobby.start_enabled());
    }
}

#[test]
fn name_request_decoder_rejects_hostile_blobs_and_extra_row_targets() {
    use crate::network::{Frame, Message, codec, peer_text_test};
    for name in peer_text_test::cases() {
        let mut bytes = codec::encode(&Frame {
            session: [7; 16],
            sequence: 0,
            message: Message::LobbyRequest(Request::Name {
                name: b"A".to_vec(),
            }),
        })
        .unwrap();
        bytes[codec::HEADER + 1] = name.len().min(255) as u8;
        bytes.splice(codec::HEADER + 2.., name.iter().copied());
        let length = (bytes.len() - codec::HEADER) as u32;
        bytes[8..12].copy_from_slice(&length.to_le_bytes());
        assert_eq!(
            codec::decode(&bytes).is_ok(),
            super::valid_name(&name),
            "{name:?}"
        );
    }
    let mut bytes = codec::encode(&Frame {
        session: [7; 16],
        sequence: 0,
        message: Message::LobbyRequest(Request::Name {
            name: b"Valid".to_vec(),
        }),
    })
    .unwrap();
    bytes.push(0); // An attempted target-row extension is never accepted.
    let length = (bytes.len() - codec::HEADER) as u32;
    bytes[8..12].copy_from_slice(&length.to_le_bytes());
    assert!(codec::decode(&bytes).is_err());
}

#[test]
fn duplicate_join_and_rename_names_receive_distinct_numbers_within_limit() {
    let mut lobby = Snapshot::host(settings(), b"player".to_vec(), 0).unwrap();
    // Two joiners using the same default name become "player 2" and "player 3".
    for (peer, token) in [(1, 1), (2, 2)] {
        lobby
            .request(
                peer,
                Request::Join {
                    name: b"player".to_vec(),
                    token,
                    release: crate::executable::release::Release::V1_4,
                },
            )
            .unwrap();
    }
    assert_eq!(lobby.rows[0].player.name, b"player");
    assert_eq!(lobby.rows[1].player.name, b"player 2");
    assert_eq!(lobby.rows[2].player.name, b"player 3");

    // Case-insensitive collision and reusing a freed number after departure.
    lobby.remove(1).unwrap();
    lobby
        .request(
            3,
            Request::Join {
                name: b"Player".to_vec(),
                token: 3,
                release: crate::executable::release::Release::V1_4,
            },
        )
        .unwrap();
    assert_eq!(lobby.rows[1].player.name, b"Player 2");

    // A 31-byte duplicate name trims the stem to stay within the 31-byte wire limit.
    let long = vec![b'a'; 31];
    lobby
        .request(
            4,
            Request::Join {
                name: long.clone(),
                token: 4,
                release: crate::executable::release::Release::V1_4,
            },
        )
        .unwrap();
    lobby
        .request(
            5,
            Request::Join {
                name: long.clone(),
                token: 5,
                release: crate::executable::release::Release::V1_4,
            },
        )
        .unwrap();
    let row4 = lobby.local_row(4).unwrap();
    let row5 = lobby.local_row(5).unwrap();
    assert_eq!(lobby.rows[row4].player.name, long);
    assert_eq!(lobby.rows[row5].player.name.len(), 31);
    assert!(lobby.rows[row5].player.name.ends_with(b" 2"));

    // Renaming to another player's name is disambiguated; changing own case is kept.
    lobby
        .request(
            2,
            Request::Name {
                name: b"player".to_vec(),
            },
        )
        .unwrap();
    assert_eq!(lobby.rows[2].player.name, b"player 3");
    lobby
        .request(
            0,
            Request::Name {
                name: b"PLAYER".to_vec(),
            },
        )
        .unwrap();
    assert_eq!(lobby.rows[0].player.name, b"PLAYER");
}

//! Synthetic peer frames and hostile display strings shared by network/UI tests.
use crate::network::{Frame, Message, chat, codec, lobby};

pub fn cases() -> Vec<Vec<u8>> {
    let mut cases = (0..=255)
        .map(|byte| vec![b'A', byte, b'B'])
        .collect::<Vec<_>>();
    cases.extend([
        b"%s %i %b0 %n %%".to_vec(),
        b"A<N<N<N B".to_vec(),
        b"A\x1b[31mB".to_vec(),
        b"A\r\nB\0ignored".to_vec(),
        (0..=255).collect(),
    ]);
    for length in [
        0, 15, 16, 17, 30, 31, 32, 127, 128, 129, 254, 255, 256, 257, 4096,
    ] {
        cases.push(vec![b'A'; length]);
    }
    cases
}

pub fn snapshot() -> lobby::Snapshot {
    lobby::Snapshot::host(
        lobby::Settings {
            name: b"Session marker".to_vec(),
            level: 300001,
            parameter_bits: 10000f32.to_bits(),
            difficulty: 0,
            map: b"Map marker".to_vec(),
            map_checksum: 0,
            release: crate::executable::release::Release::V1_4,
        },
        b"Player marker".to_vec(),
        0,
    )
    .unwrap()
}

/// Replace a wire blob after encoding valid metadata, so invalid content and
/// overlong values exercise the receiving decoder rather than sender checks.
pub fn snapshot_frame(text: &[u8], field: usize) -> Vec<u8> {
    let snapshot = snapshot();
    let marker = match field {
        0 => snapshot.settings.name.as_slice(),
        1 => snapshot.settings.map.as_slice(),
        2 => snapshot.rows[0].player.name.as_slice(),
        _ => panic!("unknown peer metadata field"),
    };
    let frame = Frame {
        session: [7; 16],
        sequence: 0,
        message: Message::Lobby(snapshot.clone()),
    };
    let mut bytes = codec::encode(&frame).unwrap();
    let at = bytes
        .windows(marker.len())
        .position(|window| window == marker)
        .unwrap();
    bytes[at - 1] = text.len().min(255) as u8;
    bytes.splice(at..at + marker.len(), text.iter().copied());
    let length = (bytes.len() - codec::HEADER) as u32;
    bytes[8..12].copy_from_slice(&length.to_le_bytes());
    bytes
}

pub fn valid_metadata(text: &[u8], field: usize) -> bool {
    (field == 2 || !text.is_empty())
        && text.len() <= 31
        && text.iter().all(|&byte| byte >= 32 && byte != 127)
}

pub fn received_snapshot(text: &[u8], field: usize) -> Option<lobby::Snapshot> {
    let bytes = snapshot_frame(text, field);
    let expected = valid_metadata(text, field);
    let decoded = codec::decode(&bytes);
    assert_eq!(
        decoded.is_ok(),
        expected,
        "metadata field {field}, bytes {text:?}"
    );
    decoded.ok().map(|frame| match frame.message {
        Message::Lobby(snapshot) => snapshot,
        _ => unreachable!(),
    })
}

pub fn received_chat(text: &[u8]) -> Option<Vec<u8>> {
    let frame = Frame {
        session: [7; 16],
        sequence: 0,
        message: Message::Chat(chat::Packet {
            sender: 1,
            recipients: 0,
            text: b"A".to_vec(),
        }),
    };
    let mut bytes = codec::encode(&frame).unwrap();
    bytes[codec::HEADER + 5] = text.len().min(255) as u8;
    bytes.splice(codec::HEADER + 6.., text.iter().copied());
    let length = (bytes.len() - codec::HEADER) as u32;
    bytes[8..12].copy_from_slice(&length.to_le_bytes());
    let decoded = codec::decode(&bytes);
    assert_eq!(
        decoded.is_ok(),
        text.len() <= chat::Packet::MAX_TEXT && !text.contains(&0),
        "chat bytes {text:?}"
    );
    decoded.ok().map(|frame| match frame.message {
        Message::Chat(packet) => packet.text,
        _ => unreachable!(),
    })
}

#[test]
fn peer_chat_all_bytes_controls_markup_and_protocol_boundaries() {
    for text in cases() {
        let _ = received_chat(&text);
    }
}

#[test]
fn peer_metadata_all_bytes_controls_markup_and_protocol_boundaries() {
    for text in cases() {
        for field in 0..3 {
            let _ = received_snapshot(&text, field);
        }
    }
}

#[test]
fn peer_metadata_tcp_probe_checks_all_bytes_and_protocol_boundaries() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
        time::Duration,
    };
    for text in cases() {
        for field in 0..3 {
            let bytes = snapshot_frame(&text, field);
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let server = thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut probe = [0; codec::HEADER];
                socket.read_exact(&mut probe).unwrap();
                assert_eq!(codec::decode(&probe).unwrap().message, Message::Probe);
                // Huge advertised frames may be rejected after their header.
                let _ = socket.write_all(&bytes);
            });
            let result = super::lobby::worker::probe_selection(address, Duration::from_secs(5));
            server.join().unwrap();
            assert_eq!(
                result.is_ok(),
                valid_metadata(&text, field),
                "field {field}, {text:?}"
            );
        }
    }
}

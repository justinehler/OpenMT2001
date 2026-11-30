//! Join feedback through the real route and loopback worker, using no retail files.
use super::{tests::*, *};
use openmt2001::network::{Frame, Message, codec};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};
const WAIT: Duration = Duration::from_secs(40);

fn route() -> Route {
    let mut route = test_route();
    route.strings[0] = route.map.clone();
    for (id, text) in [
        (0x8bb, b"Synthetic title".as_slice()),
        (0x8ba, b"Synthetic progress"),
        (0x8b9, b"Synthetic failure"),
        (0x59c, b"Synthetic cancel"),
        (0x59d, b"Synthetic acknowledge"),
    ] {
        route.strings[id] = encode(&route.map, text).unwrap();
    }
    let assets = crate::prompt::Assets::synthetic_frontend(route.strings.clone());
    route.configure_join_button(assets.frontend_dialog_buttons(1)[0]);
    route
}
fn join(route: &mut Route, selection: Selection) {
    route.join(selection, |open, _| Handle::open_isolated(open, None));
    assert_eq!(route.page, Page::Waiting);
    assert_prompt(route, 0x8ba, 0x59c, b"Synthetic progress");
}
fn assert_prompt(route: &Route, body: u32, button: u32, text: &[u8]) {
    let (dialog, _) = route.join_presentation().unwrap();
    assert_eq!(dialog.title, 0x8bb);
    assert_eq!(dialog.body, body);
    assert_eq!(dialog.buttons, [button, 0]);
    assert_eq!(dialog.button_count, 1);
    assert_eq!(dialog.callback, 0x4a6260);
    assert_eq!(dialog.portrait, crate::human_dialog::NO_PORTRAIT);
    assert!(!dialog.timeout);
    assert_eq!(
        dialog.title_text(&route.strings).unwrap(),
        encode(&route.map, b"Synthetic title").unwrap()
    );
    assert_eq!(
        dialog.paragraphs(&route.strings).unwrap(),
        vec![encode(&route.map, text).unwrap()]
    );
    let assets = crate::prompt::Assets::synthetic_frontend(route.strings.clone());
    let mut state = crate::prompt::State::default();
    state.submit(crate::prompt::Request {
        script: None,
        dialog: Some(dialog),
        title: dialog.title,
        body: dialog.body,
        dismissal_id: 0,
        card: None,
    });
    let surfaces = assets.frontend_prompt_surfaces(&state).unwrap();
    // The actual menu prompt draw path resolves body, title, and the single
    // localized button to font vertices, rather than drawing a status panel.
    assert_eq!(surfaces.len(), 5);
    assert_eq!(surfaces[2].vertices.len(), text.len() * 6);
    assert!(!surfaces[4].vertices.is_empty());
}
fn wait_failure(route: &mut Route) {
    let deadline = Instant::now() + WAIT;
    while route.join_prompt != Some(JoinPrompt::Failed) {
        assert!(Instant::now() < deadline, "join failure not delivered");
        route.poll();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(route.page, Page::Browser);
    assert!(route.visible && route.worker.is_none() && route.view.is_none());
    assert!(route.browser.selected.is_none());
    assert!(
        route.notice.is_none(),
        "raw diagnostics stay out of UI text"
    );
    assert_prompt(route, 0x8b9, 0x59d, b"Synthetic failure");
    assert!(!route.is_editing());
    route.join_right_button(true);
    acknowledge(route);
    assert!(route.join_presentation().is_some(), "right suppresses left");
    route.join_right_button(false);
    // Neither a release without a press nor clicking behind the modal dismisses it.
    route.mouse(Some([1., 1.]), false);
    route.mouse(Some([1., 1.]), true);
    route.mouse(Some([1., 1.]), false);
    assert!(route.join_presentation().is_some());
    acknowledge(route);
    assert!(route.visible && route.page == Page::Browser);
    assert!(route.join_presentation().is_none());
    assert!(
        route
            .browser_controls()
            .iter()
            .find(|c| c.0 == 0)
            .unwrap()
            .3
    );
}
fn acknowledge(route: &mut Route) {
    let [left, top, right, bottom] = route.join_button;
    let point = Some([(left + right) * 0.5, (top + bottom) * 0.5]);
    route.mouse(point, true);
    route.mouse(point, false);
}
fn read_frame(socket: &mut TcpStream) -> Frame {
    let mut bytes = vec![0; codec::HEADER];
    socket.read_exact(&mut bytes).unwrap();
    let size = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    bytes.resize(codec::HEADER + size, 0);
    socket.read_exact(&mut bytes[codec::HEADER..]).unwrap();
    codec::decode(&bytes).unwrap()
}
#[derive(Clone, Copy)]
enum Reply {
    Close,
    Timeout,
    Version,
    Full,
    Started,
    Denied,
    ChangedMap,
    ChangedSession,
}
fn loopback_failure(reply: Reply) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut selection = probe_selection(b"default", listener.local_addr().unwrap().port());
    selection.address = listener.local_addr().unwrap();
    let selected = selection.clone();
    let (finished, wait) = std::sync::mpsc::channel();
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket.set_read_timeout(Some(WAIT)).unwrap();
        socket.set_write_timeout(Some(WAIT)).unwrap();
        assert_eq!(read_frame(&mut socket).message, Message::Hello);
        if matches!(reply, Reply::Close) {
            return;
        }
        if matches!(reply, Reply::Timeout | Reply::Started) {
            // A started engine host no longer accepts/pumps lobby connections.
            // Keep the socket open until the client's actual handshake expires.
            let _ = wait.recv_timeout(WAIT);
            return;
        }
        let session = if matches!(reply, Reply::ChangedSession) {
            [9; 16]
        } else {
            selected.session
        };
        let mut welcome = codec::encode(&Frame {
            session,
            sequence: 0,
            message: Message::Welcome { slot: 1 },
        })
        .unwrap();
        if matches!(reply, Reply::Version) {
            welcome[4..6].copy_from_slice(&u16::MAX.to_le_bytes());
            socket.write_all(&welcome).unwrap();
            let _ = wait.recv_timeout(WAIT);
            return;
        }
        socket.write_all(&welcome).unwrap();
        let mut snapshot = selected.snapshot;
        if matches!(reply, Reply::Full) {
            for row in &mut snapshot.rows[1..] {
                row.player.kind = RowKind::Closed;
            }
        }
        if matches!(reply, Reply::ChangedMap) {
            snapshot.settings.map_checksum = snapshot.settings.map_checksum.wrapping_add(1);
        }
        socket
            .write_all(
                &codec::encode(&Frame {
                    session,
                    sequence: 0,
                    message: Message::Lobby(snapshot),
                })
                .unwrap(),
            )
            .unwrap();
        if matches!(reply, Reply::Denied) {
            assert!(matches!(
                read_frame(&mut socket).message,
                Message::LobbyRequest(_)
            ));
            socket
                .write_all(
                    &codec::encode(&Frame {
                        session,
                        sequence: 1,
                        message: Message::LobbyDenied,
                    })
                    .unwrap(),
                )
                .unwrap();
        }
        let _ = wait.recv_timeout(WAIT);
    });
    let mut route = route();
    join(&mut route, selection);
    wait_failure(&mut route);
    let _ = finished.send(());
    server.join().unwrap();
    route.back();
}
#[test]
fn join_host_closed_during_connect_shows_original_failure() {
    loopback_failure(Reply::Close);
}
#[test]
fn join_handshake_timeout_shows_original_failure() {
    loopback_failure(Reply::Timeout);
}
#[test]
fn join_version_mismatch_shows_original_failure() {
    loopback_failure(Reply::Version);
}
#[test]
fn join_session_full_shows_original_failure() {
    loopback_failure(Reply::Full);
}
#[test]
fn join_game_already_started_shows_original_failure() {
    loopback_failure(Reply::Started);
}
#[test]
fn join_admission_refusal_shows_original_failure() {
    loopback_failure(Reply::Denied);
}
#[test]
fn join_map_changed_after_selection_shows_original_failure() {
    loopback_failure(Reply::ChangedMap);
}
#[test]
fn join_replaced_session_shows_original_failure() {
    loopback_failure(Reply::ChangedSession);
}
#[test]
fn join_unreachable_host_shows_original_failure() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let selection = probe_selection(b"default", listener.local_addr().unwrap().port());
    drop(listener);
    let mut route = route();
    join(&mut route, selection);
    wait_failure(&mut route);
}
#[test]
fn join_worker_creation_failure_is_acknowledged_in_browser() {
    let mut route = route();
    route.join_right_button(true);
    route.join(probe_selection(b"default", 2310), |_, _| {
        Err("synthetic spawn failure".into())
    });
    assert!(route.join_modal.blocked_by_right());
    wait_failure(&mut route);
}
#[test]
fn join_cancel_retires_pending_attempt_and_keeps_browser_open() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut route = route();
    let selection = probe_selection(b"default", listener.local_addr().unwrap().port());
    route.browser.address = selection.address.to_string();
    route.browser.results.push(selection.clone());
    route.browser.selected = Some(0);
    join(&mut route, selection.clone());
    // Closing the modal retires the Handle even if connect completes later.
    acknowledge(&mut route);
    assert!(route.join_presentation().is_none());
    assert!(route.worker.is_none() && route.visible && route.page == Page::Browser);
    assert_eq!(route.browser.selection(), Some(&selection));
    for _ in 0..5 {
        route.poll();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(route.join_presentation().is_none() && route.view.is_none());
    route.back();
}
#[test]
fn join_success_clears_progress_allows_same_name_and_defers_local_map_check() {
    let mut host = host_route();
    let view = host.view.as_ref().unwrap();
    let probe = Handle::open_isolated(Open::Probe(view.address), None).unwrap();
    let deadline = Instant::now() + WAIT;
    let selection = loop {
        if let Some(Update::Probed(selection)) = probe.poll() {
            break selection;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    };
    drop(probe);
    let maps = Maps::new();
    let mut client = route();
    client.scripts = maps.0.clone();
    client.name = b"Host".to_vec();
    client.browser.join_only = true; // same selected-session join as -join IP.
    assert!(client.map_missing(&selection));
    join(&mut client, selection);
    poll_lobby_until(&mut client, |_| true);
    assert!(client.join_presentation().is_none());
    assert!(client.map_prompt.is_none());
    assert_eq!(client.page, Page::Lobby);
    // Only loss after admission returns silently (0x450160, #607).
    host.back();
    while client.page == Page::Lobby {
        assert!(Instant::now() < deadline);
        client.poll();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(client.page, Page::Browser);
    assert!(client.join_presentation().is_none() && client.notice.is_none());
    client.back();
}

#[test]
fn join_prompt_return_cancels_and_backspace_only_dismisses_progress() {
    use winit::keyboard::{KeyCode, PhysicalKey};
    for code in [KeyCode::Enter, KeyCode::Backspace] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut route = route();
        join(
            &mut route,
            probe_selection(b"default", listener.local_addr().unwrap().port()),
        );
        let mut keys = crate::desktop_quit::Keys::default();
        route.join_ui_event1(keys.sample());
        keys.physical(PhysicalKey::Code(code), true, false);
        route.join_ui_event1(keys.sample());
        assert!(route.join_presentation().is_none());
        assert_eq!(route.page, Page::Browser);
        assert!(route.visible);
        if code == KeyCode::Enter {
            assert!(route.worker.is_none());
            assert!(route.join_prompt.is_none());
        } else {
            assert!(route.worker.is_some());
            assert_eq!(route.join_prompt, Some(JoinPrompt::Connecting));
            // A failure still reopens the acknowledgement after the progress
            // modal was released, just as the retained join callback does.
            route.apply_update(Update::Failed("synthetic failure after dismissal".into()));
            assert_prompt(&route, 0x8b9, 0x59d, b"Synthetic failure");
            route.join_ui_event1(keys.sample()); // arms the replacement modal
            keys.physical(PhysicalKey::Code(code), false, false);
            route.join_ui_event1(keys.sample());
            keys.physical(PhysicalKey::Code(code), true, false);
            route.join_ui_event1(keys.sample());
            assert!(route.join_prompt.is_none() && route.worker.is_none());
        }
        route.back();
    }
}

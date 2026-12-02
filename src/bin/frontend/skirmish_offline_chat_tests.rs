use super::*;

fn route() -> Route {
    let mut route = Route::routing_test_fixture();
    route.roster_panel.test_name_fields();
    route.map = (0..95).collect();
    route.roster = Some(
        roster::State::open(
            setup::Handoff {
                level_id: 300731,
                directory: b"ImaginaryLobby".to_vec(),
                map: b"invented.lua".to_vec(),
                objective_kind: 6,
                objective_target: 2.,
                difficulty: 0,
                session_name: b"Local room".to_vec(),
            },
            openmt2001::skirmish::roster::Roster::new(
                b"Elm",
                0,
                std::array::from_fn(|i| vec![b'A' + i as u8]),
                [0; 6],
            )
            .unwrap(),
        )
        .unwrap(),
    );
    route
}

#[test]
fn offline_chat_accepts_text_and_return_keeps_the_editor_focused() {
    let mut route = route();
    assert!(
        route.is_editing(),
        "native offline lobby initially focuses the chat editor"
    );
    route.text("Kivro zupal!");
    route.erase();
    route.commit_text();
    assert!(route.is_editing(), "chat submission keeps keyboard focus");
    let state = route.roster.as_ref().unwrap();
    assert!(state.chat_input.is_empty());
    assert_eq!(state.roster.slots()[0].name, b"Elm");
    assert_eq!(state.chat_lines()[0].text, b"Elm: Kivro zupal");
    route.commit_text();
    assert_eq!(
        route.roster.as_ref().unwrap().chat_lines().len(),
        1,
        "empty input has no local echo"
    );
    route.mouse(Some([150., 110.]), true);
    route.mouse(None, false);
    route.text("x");
    route.commit_text();
    assert_eq!(
        route.roster.as_ref().unwrap().roster.slots()[0].name,
        b"Elmx"
    );
    route.mouse(Some([350., 310.]), true);
    route.mouse(None, false);
    route.text("again");
    route.commit_text();
    let state = route.roster.as_ref().unwrap();
    let lines = state.chat_lines();
    assert_eq!(lines.len(), 2);
    assert_eq!(
        lines[0].text, b"Elmx: Kivro zupal",
        "display resolves the current name"
    );
    assert_eq!(lines[1].text, b"Elmx: again");
    assert!(
        route.request.is_none(),
        "local chat cannot produce a city launch"
    );
}

#[test]
fn offline_chat_limits_input_and_keeps_the_last_ten_local_lines() {
    let mut route = route();
    assert!(route.is_editing());
    route.text(&"w".repeat(80));
    let state = route.roster.as_ref().unwrap();
    assert!(
        state.chat_input.len() < openmt2001::gameplay_values::panels::LOBBY_CHAT_MAX_BYTES,
        "synthetic font reaches the pixel limit first"
    );
    assert!(
        route
            .roster_panel
            .chat_text_width(&encode(&route.map, &state.chat_input).unwrap())
            .unwrap()
            <= openmt2001::gameplay_values::panels::LOBBY_CHAT_MAX_WIDTH
    );
    for index in 0..13 {
        route.commit_text();
        route.text(&format!("line {index}"));
    }
    route.commit_text();
    let lines = route.roster.as_ref().unwrap().chat_lines();
    assert_eq!(lines.len(), 10);
    assert_eq!(lines.last().unwrap().text, b"Elm: line 12");
}

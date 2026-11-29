use super::super::{AiScript, Initialization};
use crate::{
    player_manager::{Manager, Player, put, word},
    script_events::{Event, Host},
};

struct State {
    script: AiScript,
    profiles: Vec<[u8; 0x650]>,
    manager: Manager,
}

impl State {
    fn initialized() -> Self {
        let mut state = Self {
            script: AiScript::new().unwrap(),
            profiles: vec![[0; 0x650]; 10],
            manager: Manager {
                bytes: [0; 0x28],
                // Character order deliberately differs from roster order.
                players: [(7, 0x2000), (2, 0x1000)]
                    .into_iter()
                    .map(|(character, reference)| {
                        let mut bytes = vec![0; 0x2400];
                        put(&mut bytes, 0x150, character);
                        Player {
                            reference,
                            bytes,
                            auxiliaries: vec![],
                        }
                    })
                    .collect(),
            },
        };
        for (character, slot) in [(7, 0), (2, 1)] {
            put(
                &mut state.profiles[character],
                0,
                state.manager.players[slot].reference,
            );
            state.profiles[character][4] = 1;
        }
        state
            .script
            .initialize(
                &mut Initialization::<64> {
                    precision: crate::x87::Precision::Pc64,
                    profiles: &mut state.profiles,
                    manager: &mut state.manager,
                    category_counts: &mut [0; 52 * 45],
                    chains: &std::array::from_fn(|_| vec![]),
                    buildings: &[],
                    businesses: &mut [],
                    catalog: &crate::business_pool::BusinessCatalog::from_rows([[0; 116]; 45]),
                    products: &[[[u32::MAX, 0]; 6]; 45],
                    planner: None,
                    ownership: &crate::ai_ownership::Storage::default(),
                    difficulty: 1,
                    current_hour: 0,
                    count_tick: None,
                },
                br#"
                function EVENT_LoadHseKeepingTimetable(a) end
                function EVENT_LoadBuyBlockTimetable(a) end
                function EVENT_LoadDifficultyVariables(a) end
                function EVENT_LoadBuildTimes(a) end
                function EVENT_LoadScoreData(a) end
                function capture(...) result_count=arg.n; result=arg[1] end
                function traits(a,x,y) capture(AiChars[a]:SetTraits(x,y)) end
                function flags(a,x) capture(AiChars[a]:SetDebugFlags(x)) end
                function maximum(a,x) capture(AiChars[a]:SetMaxBusinesses(x)) end
                function count(a) capture(AiChars[a]:GetNumBusinesses()) end
                function difficulty(a,x) capture(AiChars[a]:SetPlayerDifficulty(x)) end
                "#,
                None,
            )
            .unwrap();
        state
    }

    fn call(&mut self, event: &str, arguments: &[f64]) {
        self.script
            .call(
                &mut self.profiles,
                &mut self.manager.players,
                event,
                arguments,
                0,
            )
            .unwrap();
    }

    fn execute(&mut self, source: &str) {
        self.script
            .load(
                &mut self.profiles,
                &mut self.manager.players,
                source.as_bytes(),
                None,
                0,
            )
            .unwrap();
    }

    fn result_count(&mut self) -> Option<f64> {
        self.script.runtime.number("result_count").unwrap()
    }
}

#[test]
fn all_five_methods_are_callable_after_initialization_on_live_records() {
    let mut state = State::initialized();
    let original_profiles = state.profiles.clone();
    let original_players: Vec<_> = state
        .manager
        .players
        .iter()
        .map(|p| p.bytes.clone())
        .collect();

    state.call("traits", &[7., 257.9, -258.9]);
    assert_eq!(state.result_count(), Some(0.));
    state.call("maximum", &[7., -12.9]);
    assert_eq!(state.result_count(), Some(0.));
    let mut expected = original_profiles;
    expected[7][0x31] = 1;
    expected[7][0x32] = 254;
    put(&mut expected[7], 0xc, (-12_i32) as u32);
    assert_eq!(
        state.profiles, expected,
        "only the selected live profile changes"
    );

    state.call("flags", &[7., 0.]);
    assert_eq!(state.result_count(), Some(0.));
    state.call("flags", &[7., 1.9]);
    state.call("flags", &[7., 2.9]);
    state.call("flags", &[7., 2.]); // Repeated calls do not toggle.
    state.call("difficulty", &[7., 2.9]);
    assert_eq!(state.result_count(), Some(0.));
    let mut expected_player = original_players[0].clone();
    expected_player[0x13c0..0x13c3].fill(1);
    put(&mut expected_player, 0x13f4, 2);
    assert_eq!(state.manager.players[0].bytes, expected_player);
    assert_eq!(state.manager.players[1].bytes, original_players[1]);
    assert_eq!(state.profiles, expected);

    // The normal controller queries the difficulty row through this SAME player.
    state.profiles[7][0x5a8 + 36] = 11;
    state.profiles[7][0x5a8 + 72] = 29;
    assert_eq!(
        crate::ai_actions::queries::limit(&state.manager.players[0], &state.profiles, false)
            .unwrap(),
        29
    );
    state.call("difficulty", &[7., 1.]);
    assert_eq!(
        crate::ai_actions::queries::limit(&state.manager.players[0], &state.profiles, false)
            .unwrap(),
        11
    );

    // Read the ownership count again after a native owner update, including
    // its unsigned high bit. The adjacent allocation capacity is different.
    for value in [3_u16, 0x8000, 0xffff] {
        state.manager.players[0].bytes[0xb44..0xb46].copy_from_slice(&value.to_le_bytes());
        state.manager.players[0].bytes[0xb46..0xb48].copy_from_slice(&7_u16.to_le_bytes());
        let before = state.manager.players[0].bytes.clone();
        state.call("count", &[7.]);
        assert_eq!(state.result_count(), Some(1.));
        assert_eq!(
            state.script.runtime.number("result").unwrap(),
            Some(f64::from(value))
        );
        assert_eq!(state.manager.players[0].bytes, before);
    }
}

#[test]
fn setters_keep_lua_number_conversion_and_native_integer_widths() {
    let mut state = State::initialized();
    for (arguments, expected) in [
        ("'257.9','-258.9'", [1, 254]),
        ("nil,'12.9'", [0, 12]),
        ("{}", [0, 0]),
        ("'not a number',{}", [0, 0]),
        ("", [0, 0]),
        ("4294967297.9,-4294967297.9,99", [1, 255]),
    ] {
        state.execute(&format!("capture(AiChars[7]:SetTraits({arguments}))"));
        assert_eq!(&state.profiles[7][0x31..0x33], &expected, "{arguments}");
        assert_eq!(state.result_count(), Some(0.));
    }
    for (arguments, expected) in [
        ("'14.9'", 14),
        ("'-14.9'", -14),
        ("nil", 0),
        ("{}", 0),
        ("'not a number'", 0),
        ("", 0),
        ("4294967297.9,99", 1),
        ("-4294967297.9", -1),
    ] {
        state.execute(&format!(
            "capture(AiChars[7]:SetMaxBusinesses({arguments}))"
        ));
        assert_eq!(
            word(&state.profiles[7], 0xc) as i32,
            expected,
            "{arguments}"
        );
        assert_eq!(state.result_count(), Some(0.));
        state.execute(&format!(
            "capture(AiChars[7]:SetPlayerDifficulty({arguments}))"
        ));
        assert_eq!(
            word(&state.manager.players[0].bytes, 0x13f4) as i32,
            expected,
            "{arguments}"
        );
        assert_eq!(state.result_count(), Some(0.));
    }
    for (arguments, expected) in [
        ("'0.9'", [1, 0, 0]),
        ("'1.9'", [0, 0, 1]),
        ("'2.9'", [0, 1, 0]),
        ("nil", [1, 0, 0]),
        ("{}", [1, 0, 0]),
        ("'not a number'", [1, 0, 0]),
        ("", [1, 0, 0]),
        ("4294967297.9,99", [0, 0, 1]),
        ("-1", [0, 0, 0]),
        ("3", [0, 0, 0]),
    ] {
        state.manager.players[0].bytes[0x13c0..0x13c3].fill(0);
        state.execute(&format!("capture(AiChars[7]:SetDebugFlags({arguments}))"));
        assert_eq!(
            &state.manager.players[0].bytes[0x13c0..0x13c3],
            &expected,
            "{arguments}"
        );
        assert_eq!(state.result_count(), Some(0.));
    }
    state.execute("capture(AiChars[7]:GetNumBusinesses({},'ignored'))");
    assert_eq!(state.result_count(), Some(1.));
}

#[test]
fn profile_setters_and_unknown_flags_do_not_dereference_an_unlinked_player() {
    let mut state = State::initialized();
    state.execute(
        "AiChars[9]:SetTraits(3,4); AiChars[9]:SetMaxBusinesses(-7); AiChars[9]:SetDebugFlags(99)",
    );
    assert_eq!(&state.profiles[9][0x31..0x33], &[3, 4]);
    assert_eq!(word(&state.profiles[9], 0xc) as i32, -7);
    for expression in [
        "AiChars[9]:SetDebugFlags(0)",
        "AiChars[9]:GetNumBusinesses()",
        "AiChars[9]:SetPlayerDifficulty(1)",
    ] {
        let before: Vec<_> = state
            .manager
            .players
            .iter()
            .map(|p| p.bytes.clone())
            .collect();
        let error = state
            .script
            .load(
                &mut state.profiles,
                &mut state.manager.players,
                expression.as_bytes(),
                None,
                0,
            )
            .unwrap_err();
        assert!(error.contains("player link is unresolved"), "{error}");
        assert_eq!(
            state
                .manager
                .players
                .iter()
                .map(|p| p.bytes.clone())
                .collect::<Vec<_>>(),
            before
        );
    }
}

#[test]
fn bootstrap_overwrites_difficulty_before_the_score_event() {
    let mut state = State::initialized();
    state.execute(
        r#"
        function EVENT_LoadDifficultyVariables(a) AiChars[a]:SetPlayerDifficulty(2) end
        function EVENT_LoadScoreData(a) AiChars[7]:SetPlayerDifficulty(0) end
    "#,
    );
    state
        .script
        .initialize_players(&mut state.profiles, 0, 1, &mut state.manager, None)
        .unwrap();
    assert_eq!(word(&state.manager.players[0].bytes, 0x13f4), 1);
    assert_eq!(word(&state.manager.players[1].bytes, 0x13f4), 1);
    state.call("EVENT_LoadScoreData", &[0.]);
    assert_eq!(word(&state.manager.players[0].bytes, 0x13f4), 0);
    assert_eq!(word(&state.manager.players[1].bytes, 0x13f4), 1);
}

#[test]
fn synchronous_and_deferred_events_share_the_live_split_roster() {
    let mut state = State::initialized();
    state.execute(
        r#"
        function EVENTINITIALISE_Setup(a)
            AiChars[a]:SetTraits(5,6); AiChars[a]:SetMaxBusinesses(8)
        end
        function EVENT_Setup(a)
            AiChars[a]:SetPlayerDifficulty(2); AiChars[7]:SetDebugFlags(1)
            observed=AiChars[a]:GetNumBusinesses(); return 2
        end
    "#,
    );
    state.manager.players[1].bytes[0xb44..0xb46].copy_from_slice(&17_u16.to_le_bytes());
    let (before, rest) = state.manager.players.split_at_mut(1);
    let (current, after) = rest.split_first_mut().unwrap();
    let mut players = crate::player_messages::SplitPlayers {
        before,
        current,
        after,
    };
    let pending = state
        .script
        .trigger(&mut state.profiles, &mut players, "Setup", 2, 0)
        .unwrap()
        .unwrap();
    assert_eq!(pending.remaining, 2);
    assert_eq!(&state.profiles[2][0x31..0x33], &[5, 6]);
    assert_eq!(word(&state.profiles[2], 0xc), 8);
    assert_eq!(word(&players.current.bytes, 0x13f4), 2);
    assert_eq!(players.before[0].bytes[0x13c2], 1);
    assert_eq!(state.script.runtime.number("observed").unwrap(), Some(17.));

    players.current.bytes[0xb44..0xb46].copy_from_slice(&23_u16.to_le_bytes());
    put(&mut players.current.bytes, 0x13f4, 0);
    players.before[0].bytes[0x13c2] = 0;
    let result = state
        .script
        .event_host(&mut state.profiles, &mut players, 0)
        .invoke(
            Event {
                remaining: 0,
                ..pending
            },
            &mut crate::script_events::Events::default(),
        )
        .unwrap();
    assert_eq!(result, Some(2.));
    assert_eq!(word(&players.current.bytes, 0x13f4), 2);
    assert_eq!(players.before[0].bytes[0x13c2], 1);
    assert_eq!(state.script.runtime.number("observed").unwrap(), Some(23.));
    state
        .script
        .runtime
        .release_reference(pending.reference)
        .unwrap();
}

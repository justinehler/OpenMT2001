//! Original-backed coverage of the ordinary Session and V2 continuation paths.
use super::*;

fn player_rng_words(player: &crate::player_manager::Player) -> (Option<[u32; 5]>, [u32; 5]) {
    let words = |bytes: &[u8]| {
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()))
    };
    // 48c5d0 allocates only 0x224 bytes for kind 0. The RNG at +0x224
    // belongs to the 0x1e50-byte AI extension (466614), for kinds 1/2.
    let ai = match crate::player_manager::word(&player.bytes, 0x154) {
        0 => None,
        1 | 2 => Some(words(&player.bytes[0x224..0x238])),
        kind => panic!("unexpected player kind {kind}"),
    };
    // Every player owns an account at +0x21c; 41bae4 places its RNG at +0x1c.
    let account = player
        .auxiliaries
        .iter()
        .find(|a| a.reference == crate::player_manager::word(&player.bytes, 0x21c))
        .unwrap();
    (ai, words(&account.bytes[0x1c..0x30]))
}

#[test]
fn player_rng_snapshot_handles_real_human_and_ai_record_lengths() {
    use crate::player_manager::{Auxiliary, Player, put};

    let account_words = [0x1234_5678, 0x343fd, 0x269ec3, 0x3000, 0x1000];
    let ai_words = [0x8765_4321, 0x343fd, 0x269ec3, 0x5000, 0x2000];
    for kind in 0..=2 {
        let mut player = Player {
            reference: 0x1000,
            bytes: vec![0xa5; if kind == 0 { 0x224 } else { 0x1e50 }],
            auxiliaries: vec![
                Auxiliary {
                    reference: 0x4000,
                    bytes: [0xcc; 0x30],
                },
                Auxiliary {
                    reference: 0x2000,
                    bytes: [0x5a; 0x30],
                },
            ],
        };
        put(&mut player.bytes, 0x154, kind);
        put(&mut player.bytes, 0x21c, 0x2000);
        for (i, value) in account_words.into_iter().enumerate() {
            put(&mut player.auxiliaries[1].bytes, 0x1c + i * 4, value);
        }
        if kind != 0 {
            for (i, value) in ai_words.into_iter().enumerate() {
                put(&mut player.bytes, 0x224 + i * 4, value);
            }
        }
        let expected_ai = (kind != 0).then_some(ai_words);
        assert_eq!(player_rng_words(&player), (expected_ai, account_words));
        put(&mut player.auxiliaries[1].bytes, 0x1c, 7);
        assert_eq!(
            player_rng_words(&player),
            (expected_ai, [7, 0x343fd, 0x269ec3, 0x3000, 0x1000])
        );
        if kind != 0 {
            put(&mut player.bytes, 0x224, 9);
            assert_eq!(player_rng_words(&player).0.unwrap()[0], 9);
        }
    }
}

#[test]
#[ignore = "requires supplied v1.4 level scripts, archive, models and parameters"]
fn ordinary_script_rng_continues_after_save_without_touching_other_streams() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let _warnings = crate::lua4::deny_warnings();
            let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
            let executable = read("EXE");
            let directory = read("ARCHIVE_DIR");
            let archive = read("ARCHIVE_BIN");
            let build = read("BUILD_FILE");
            let parameters = read("PARAMETERS");
            let timetable = read("TIMETABLE");
            let image = crate::pe::PeImage::parse(&executable).unwrap();
            let board = crate::board::Board::from_v14(&image).unwrap();
            let file = crate::build_file::BuildFile::parse(&build).unwrap();
            let index =
                crate::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
            let default = crate::fixtures::path("DEFAULT_SETTINGS");
            let scripts = default.parent().unwrap().parent().unwrap();
            let names = std::array::from_fn(|_| Vec::new());
            let inputs = || Inputs {
                tree_locators: None,
                image: &image,
                board: &board,
                file: &file,
                people: crate::people::PeopleModels::load(&image, &index, &archive).unwrap(),
                vehicle_models: crate::traffic::road::models::Models::from_original(
                    &image, &index, &archive,
                )
                .unwrap(),
                transport_models: crate::traffic::models::Models::from_original(
                    &image, &index, &archive,
                )
                .unwrap(),
                road_routes: read("ROAD_ROUTE_TABLE"),
                scripts,
                parameters: std::str::from_utf8(&parameters).unwrap(),
                era_styles: load_era_styles(crate::fixtures::path("PARAMETERS").parent().unwrap())
                    .unwrap(),
                timetable: std::str::from_utf8(&timetable).unwrap(),
                // SCENARIO5 supplies a human and an AI; SCENARIO3 has only a human.
                scenario: "SCENARIO5",
                difficulty: 0,
                selected_character: 4,
                profile_name: b"Level script bindings",
                character_names: &names,
            };
            let policy = || Policy {
                seed: 0x1234_5678,
                auxiliary_prior_bytes: [0; 0x11c],
            };
            let assets = CommandAssets {
                image: &image,
                board: &board,
                file: &file,
            };
            let mut session = Session::initialize(inputs(), policy()).unwrap();
            let define = |session: &mut Session<'_>| {
                session
                    .scripts
                    .runtime
                    .execute(
                        "test catch",
                        b"function CATCHEVENT_RandomTest() draw=Random.ZeroTo(2.9) end",
                        &mut |_, _| Err("declaration called host".into()),
                    )
                    .unwrap();
            };
            let streams = |session: &Session<'_>| {
                (
                    session.event_cards.rng,
                    session.procedural_random_state,
                    session.particle_random_state,
                    session.credit_random_state,
                    session.random_registry.process,
                    session
                        .roster
                        .manager
                        .players
                        .iter()
                        .map(player_rng_words)
                        .collect::<Vec<_>>(),
                )
            };
            define(&mut session);
            session.script_random_state = 0x1234_5678;
            session.procedural_random_state = 0x8765_4321;
            let before = streams(&session);
            session
                .dispatch_session_event("RandomTest", 0, &assets, false)
                .unwrap();
            assert_eq!(session.scripts.runtime.number("draw").unwrap(), Some(2.));
            assert_eq!(session.script_random_state, 0xb3e9_7b5b);
            assert_eq!(streams(&session), before);
            let observe_player = |session: &mut Session<'_>| {
                session.scripts.runtime.execute(
                    "player catch",
                    b"function CATCHEVENT_PlayerTest() cash=Player.GetMoney(); worth=Player.GetWorth() end",
                    &mut |_, _| Err("declaration called host".into()),
                ).unwrap();
                session.dispatch_session_event("PlayerTest", 0, &assets, false).unwrap();
                let cash = session.scripts.runtime.number("cash").unwrap().unwrap();
                assert_eq!(session.scripts.runtime.number("worth").unwrap(), Some(cash));
                cash
            };
            let first = session.roster.status.current_player;
            let first_slot = session.roster.manager.players.iter()
                .position(|p| p.reference == first).unwrap();
            session.world.ledgers.players[first_slot].cash = 123.75;
            assert_eq!(observe_player(&mut session), 123.75);
            let other_slot = session.roster.manager.players.iter()
                .position(|p| p.reference != first).unwrap();
            session.roster.status.current_player = session.roster.manager.players[other_slot].reference;
            session.world.ledgers.players[other_slot].cash = -42.5;
            assert_eq!(observe_player(&mut session), -42.5);
            let bytes = session.save_v2(&image, [[0; 196]; 2], 1).unwrap();
            let saved = crate::save::SaveFile::parse(&bytes).unwrap();
            let mut resumed = Session::load_original(inputs(), policy(), &bytes).unwrap();
            resumed
                .restore_v2_extension_with_image(&saved, &image, crate::compatibility::Mode::Modern)
                .unwrap()
                .unwrap();
            assert_eq!(resumed.script_random_state, session.script_random_state);
            assert_eq!(resumed.procedural_random_state, 0x8765_4321);
            assert_eq!(streams(&resumed), streams(&session));
            assert_eq!(observe_player(&mut resumed), -42.5);
            resumed.roster.status.current_player = first;
            assert_eq!(observe_player(&mut resumed), 123.75);
            define(&mut resumed);
            for session in [&mut session, &mut resumed] {
                let before = streams(session);
                session
                    .dispatch_session_event("RandomTest", 0, &assets, false)
                    .unwrap();
                assert_eq!(session.scripts.runtime.number("draw").unwrap(), Some(1.));
                assert_eq!(session.script_random_state, 0x5b3f_58b2);
                assert_eq!(streams(session), before);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

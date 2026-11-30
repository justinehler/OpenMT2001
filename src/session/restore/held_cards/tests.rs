use super::*;
use crate::{
    level_startup::Roster,
    player_manager::{Player, RandomRegistry, put, word},
    save::{SaveFile, restore},
    session::restore::construction::tests::{image_bytes, save, world},
};

fn receiver(player: &Player) -> &[u8; 48] {
    let reference = word(&player.bytes, 0x21c);
    &player
        .auxiliaries
        .iter()
        .find(|a| a.reference == reference)
        .unwrap()
        .bytes
}

// Native-format save, native player constructor/prefix reader, and the same
// request adapter used by Session::restore_original_state. No original inputs.
fn load(
    image: &PeImage<'_>,
    cards: &[u32],
    kind: u32,
    retained_runtime: bool,
) -> (Roster, event_cards::Deck, crate::clock::Clock) {
    let (mut source, mut roster) = world(image);
    let template = roster.manager.players[0].bytes.clone();
    roster.manager.players = cards
        .iter()
        .enumerate()
        .map(|(slot, card)| {
            let mut bytes = template.clone();
            put(&mut bytes, 0x154, kind);
            put(&mut bytes, 0x1b8, *card);
            Player {
                reference: 0x1000 + slot as u32 * 0x1000,
                bytes,
                auxiliaries: vec![],
            }
        })
        .collect();
    source.clock.timing = [624, 624, 624, 624, 0, 1];
    let bytes = save(&mut source, &roster, &[]);
    let saved = SaveFile::parse(&bytes).unwrap();
    let mut roster = Roster::new([0; 40]).unwrap();
    let mut registry = RandomRegistry {
        process: [17, 0x343fd, 0x269ec3],
        head: 0,
        tail: 0,
    };
    let mut ready = 0;
    let mut metadata = [[0; 48]; 6];
    let mut current = 0;
    let mut next = 0x20000000;
    let mut deck = event_cards::Deck::new([19, 0x343fd, 0x269ec3]);
    let mut expected = event_cards::Deck::new([19, 0x343fd, 0x269ec3]);
    for player in saved.players().unwrap() {
        let mut construction = crate::player_constructor::RosterConstruction {
            image,
            registry: &mut registry,
            global_reset: &mut ready,
            allocate: &mut |size| {
                let reference = next;
                next += (size as u32 + 0xfff) & !0xfff;
                Ok(Some(crate::player_constructor::Allocation {
                    reference,
                    bytes: vec![0; size],
                }))
            },
            external_rng_link: &mut |_, _| panic!("all RNG links belong to the roster"),
        };
        let mut held = None;
        restore::player(
            &player,
            &mut roster.manager,
            &mut restore::PlayerContext {
                profiles: &mut roster.profiles,
                construction: &mut construction,
                metadata: &mut metadata,
                current_player: &mut current,
                initial_cash: 10000.,
            },
            |_, card, _| {
                held = Some(card);
                Ok(())
            },
        )
        .unwrap();
        let before = *receiver(roster.manager.players.last().unwrap());
        if let Some(card) = held {
            let mut messages = player_messages::Context {
                arena: player_messages::Arena { next },
                current_player: current,
                network: [false; 2],
                prior: [0; 48],
            };
            super::restore(
                card,
                &mut roster.manager,
                &mut deck,
                &mut messages,
                image,
                0,
                retained_runtime,
            )
            .unwrap();
            next = messages.arena.next;
            expected.draw_specific(card, |_, _| Ok(())).unwrap();
        }
        if !retained_runtime {
            assert_eq!(
                *receiver(roster.manager.players.last().unwrap()),
                before,
                "load must preserve the constructor's idle receiver, countdown and RNG"
            );
        }
        assert_eq!(deck.rng, expected.rng);
        assert_eq!(deck.cards, expected.cards);
        assert_eq!(deck.used, expected.used);
        assert_eq!(deck.remaining, expected.remaining);
    }
    roster.status.current_player = current;
    (roster, deck, saved.clock().unwrap())
}

fn consume_ai(player: &mut Player, profiles: &mut [[u8; 0x650]], image: &PeImage<'_>) {
    crate::ai_messages::consume(
        player,
        &mut crate::ai_messages::Context {
            image,
            profiles,
            buildings: &[],
            auction: None,
        },
        |call, _, _| panic!("unexpected card inbox callback {call:?}"),
    )
    .unwrap();
}

#[test]
fn held_card_load_queues_one_reply_per_player_and_preserves_deck_rng() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    // Reverse the requested IDs to detect changes to deck rebuild/RNG order.
    let (mut roster, deck, _) = load(&image, &[71, 4], 1, false);
    for (slot, card) in [71, 4].into_iter().enumerate() {
        let player = &mut roster.manager.players[slot];
        assert_eq!(word(receiver(player), 0x18), 0);
        assert_eq!(word(&player.bytes, 0x1b8), card);
        assert_eq!(word(&player.bytes, 0x214), 1);
        let head = word(&player.bytes, 0x218);
        let packet = &player
            .auxiliaries
            .iter()
            .find(|a| a.reference == head)
            .unwrap()
            .bytes;
        assert_eq!(word(packet, 4), 0x33);
        assert_eq!([packet[0x14], packet[0x15]], [255, slot as u8]);
        assert_eq!(word(packet, 0x18), card);
        assert_eq!(word(packet, 0x2c), 0);
        assert_eq!(deck.used[card as usize], 1);
        consume_ai(player, &mut roster.profiles, &image);
        assert_eq!(word(receiver(player), 4), card);
        assert_eq!(word(receiver(player), 0x18), 1);
        assert_eq!(word(&player.bytes, 0x214), 0);
    }
}

#[test]
fn held_card_load_reply_precedes_later_live_replies() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let (mut roster, _, _) = load(&image, &[71], 1, false);
    let mut messages = player_messages::Context {
        arena: player_messages::Arena { next: 0x30000000 },
        current_player: roster.status.current_player,
        network: [false; 2],
        prior: [0; 48],
    };
    messages
        .produce(
            [0, -1, 0x33, 4, 0, 0, 0, -999],
            &mut roster.manager,
            |_, _| panic!("reply must queue locally"),
        )
        .unwrap();
    let player = &mut roster.manager.players[0];
    assert_eq!(word(&player.bytes, 0x214), 2);
    for (card, remaining) in [(71, 1), (4, 0)] {
        consume_ai(player, &mut roster.profiles, &image);
        assert_eq!(word(receiver(player), 4), card);
        assert_eq!(word(&player.bytes, 0x214), remaining);
    }
}

#[test]
fn held_card_load_engine_extension_prepass_preserves_constructor_references() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let (roster, _, _) = load(&image, &[71, 4], 1, true);
    let (without_cards, _, _) = load(&image, &[0, 0], 1, true);
    for (player, plain) in roster
        .manager
        .players
        .iter()
        .zip(&without_cards.manager.players)
    {
        assert_eq!(player.reference, plain.reference);
        assert_eq!(word(&player.bytes, 0x214), 0);
        assert_eq!(word(&player.bytes, 0x218), 0);
        assert_eq!(word(receiver(player), 0x18), 1);
        assert_eq!(word(receiver(player), 4), word(&player.bytes, 0x1b8));
        assert_eq!(
            player
                .auxiliaries
                .iter()
                .map(|a| a.reference)
                .collect::<Vec<_>>(),
            plain
                .auxiliaries
                .iter()
                .map(|a| a.reference)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn no_held_card_load_leaves_inbox_receiver_and_deck_unchanged() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    for kind in [0, 1] {
        let (roster, deck, _) = load(&image, &[0], kind, false);
        let player = &roster.manager.players[0];
        assert_eq!(word(&player.bytes, 0x1b8), 0);
        assert_eq!(word(&player.bytes, 0x214), 0);
        assert_eq!(word(&player.bytes, 0x218), 0);
        assert_eq!(word(receiver(player), 0x18), 0);
        assert_eq!(deck.remaining, 83);
        assert!(deck.used.iter().all(|used| *used == 0));
    }
}

#[test]
fn held_card_load_human_receiver_waits_for_controller_inbox() {
    let bytes = image_bytes();
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let (mut roster, _, _) = load(&image, &[71], 0, false);
    let player = &mut roster.manager.players[0];
    assert_eq!(word(receiver(player), 0x18), 0);
    assert_eq!(word(&player.bytes, 0x214), 1);
    crate::player_tick::advance_human(player, |player| {
        crate::human_messages::consume(
            player,
            &crate::human_messages::World {
                image: &image,
                actors: &[],
                categories: &[],
                buildings: &[],
                businesses: &[],
                catalog: &[],
            },
            |call, _| panic!("card receipt must not open a dialog {call:?}"),
        )
    })
    .unwrap();
    assert_eq!(word(receiver(player), 0x18), 1);
    assert_eq!(word(receiver(player), 4), 71);
    assert_eq!(word(&player.bytes, 0x214), 0);
}

#[test]
#[ignore = "requires original game assets and SAVE_ONE"]
fn held_card_load_original_save_uses_session_request_adapter() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
            let executable = read("EXE");
            let image = PeImage::parse(&executable).unwrap();
            let board = crate::board::Board::from_v14(&image).unwrap();
            let build = read("BUILD_FILE");
            let file = crate::build_file::BuildFile::parse(&build).unwrap();
            let archive = read("ARCHIVE_BIN");
            let directory = read("ARCHIVE_DIR");
            let index =
                crate::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
            let parameters = read("PARAMETERS");
            let timetable = read("TIMETABLE");
            let scripts = crate::fixtures::path("EXE")
                .parent()
                .unwrap()
                .join("scripts");
            let names = std::array::from_fn(|_| Vec::new());
            let mut saved = read("SAVE_ONE");
            let parsed = SaveFile::parse(&saved).unwrap();
            assert!(
                crate::save::extension::Extension::parse(&parsed)
                    .unwrap()
                    .is_none()
            );
            let prefix = parsed
                .sections
                .iter()
                .find(|s| s.tag == 0x40)
                .unwrap()
                .offset
                + 8;
            put(&mut saved, prefix + 0x1b4, 71);
            let mut session = crate::session::Session::load_original(
                crate::session::Inputs {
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
                    scripts: &scripts,
                    parameters: std::str::from_utf8(&parameters).unwrap(),
                    era_styles: crate::session::load_era_styles(
                        crate::fixtures::path("PARAMETERS").parent().unwrap(),
                    )
                    .unwrap(),
                    timetable: std::str::from_utf8(&timetable).unwrap(),
                    scenario: "SCENARIO3",
                    difficulty: 1,
                    selected_character: 4,
                    profile_name: b"Held card load test",
                    character_names: &names,
                },
                crate::session::Policy {
                    seed: 0x12345678,
                    auxiliary_prior_bytes: [0; 0x11c],
                },
                &saved,
            )
            .unwrap();
            let player = &mut session.roster.manager.players[0];
            assert_eq!(word(receiver(player), 0x18), 0);
            assert_eq!(word(&player.bytes, 0x214), 1);
            assert_eq!(session.event_cards.used[71], 1);
            // Original saved countdown can postpone a human controller's inbox.
            for _ in 0..20 {
                crate::player_tick::advance_human(player, |player| {
                    crate::human_messages::consume(
                        player,
                        &crate::human_messages::World {
                            image: &image,
                            actors: &[],
                            categories: &[],
                            buildings: &[],
                            businesses: &[],
                            catalog: &[],
                        },
                        |call, _| panic!("unexpected card receipt presentation {call:?}"),
                    )
                })
                .unwrap();
                if word(&player.bytes, 0x214) == 0 {
                    break;
                }
            }
            assert_eq!(word(receiver(player), 0x18), 1);
            assert_eq!(word(receiver(player), 4), 71);
            assert_eq!(word(&player.bytes, 0x214), 0);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn held_card_load_one_tick_before_hour_waits_until_next_hour() {
    let mut bytes = image_bytes();
    // Synthetic controller vtable for normal player_tick/ai_tick dispatch.
    put(&mut bytes, 0x525c88 - 0x400000 + 0x200 + 4, 0x469210);
    put(&mut bytes, 0x525c88 - 0x400000 + 0x200 + 8, 0x466ca0);
    let image = crate::game_data::test_support::session_image(&bytes).unwrap();
    let (mut roster, _, mut clock) = load(&image, &[1], 1, false);
    let mut controls = crate::scheduler::Controls {
        iterations: 626,
        abort: false,
        alternate_script_active: false,
        network_enabled: false,
        network_override: false,
        deadline: u32::MAX,
        gate_32: false,
        gate_32_offset: false,
        before_six_sound: 0,
    };
    let mut submitted = Vec::new();
    let mut order = Vec::new();
    crate::scheduler::advance(&mut clock, &mut controls, |event, clock, _| {
        match event {
            crate::scheduler::Event::AdvanceHour => {
                order.push((clock.timing[0], "hour"));
                crate::ai_hourly::advance(
                    &mut roster.manager.players,
                    clock.hour(),
                    &mut crate::ai_hourly::Callbacks {
                        update: &mut |_, player| {
                            crate::ai_hourly::update(player, &[0; 6], &image, |update, player| {
                                let crate::ai_hourly::UpdateCall::Retire { account } = update
                                else {
                                    panic!("non-targeted card must retire");
                                };
                                let targets = event_cards::lifecycle::Targets {
                                    buildings: &[],
                                    businesses: &[],
                                    categories: &[],
                                    players: &[],
                                    nodes: &[],
                                };
                                event_cards::lifecycle::retire(
                                    player,
                                    account,
                                    |p, a| targets.validate(p, a, &image),
                                    |command, _| {
                                        submitted.push((clock.timing[0], command.card));
                                        Ok(())
                                    },
                                )?;
                                Ok(())
                            })
                        },
                        delay: &mut |_| Ok(0),
                    },
                )?;
                if clock.timing[0] == 625 {
                    assert!(submitted.is_empty(), "idle at the first hourly pass");
                    assert_eq!(word(&roster.manager.players[0].bytes, 0x214), 1);
                }
            }
            crate::scheduler::Event::Helper(0x48cea0) => {
                crate::player_tick::advance(
                    &mut roster.manager,
                    &mut crate::player_tick::Controls {
                        network_enabled: false,
                        network_override: false,
                        current_player: roster.status.current_player,
                    },
                    &image,
                    |event, manager, _| {
                        if let crate::player_tick::Event::Controller {
                            controller: crate::executable::identity::Controller::Ai,
                            ..
                        } = event
                        {
                            crate::ai_tick::advance(
                                &mut manager.players[0],
                                &mut roster.profiles,
                                &mut crate::ai_tick::Controls {
                                    normal_tick: clock.timing[0],
                                    day_tick: clock.timing[3],
                                    event_gate: false,
                                },
                                &image,
                                |call, player, profiles, _| {
                                    if call.address == 0x469210 {
                                        if word(&player.bytes, 0x214) != 0 {
                                            order.push((clock.timing[0], "inbox"));
                                        }
                                        consume_ai(player, profiles, &image);
                                    }
                                    Ok(0)
                                },
                            )?;
                        }
                        Ok(())
                    },
                )?;
            }
            _ => {}
        }
        Ok(0)
    })
    .unwrap();
    assert_eq!(order, [(625, "hour"), (625, "inbox"), (1250, "hour")]);
    assert_eq!(submitted, [(1250, 1)]);
    assert_eq!(word(receiver(&roster.manager.players[0]), 0x18), 0);
}

use super::*;

#[test]
#[ignore = "requires original v1.4 assets and scripts; Host Save As across a held-card import and auction"]
fn session_save_player_allocations_survive_native_import_and_auction() {
    player_allocation_roundtrip(None);
    if let Some(path) = openmt2001::fixtures::optional("PLAYER_ALLOCATION_SAVE") {
        player_allocation_roundtrip(Some(path));
    }
}

fn player_allocation_roundtrip(fixture: Option<std::path::PathBuf>) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            eprintln!(
                "player allocation fixture: {}",
                if fixture.is_some() {
                    "supplied"
                } else {
                    "built-in"
                }
            );
            use crate::fresh_city::{CommandAssets, Inputs, Policy};
            let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
            let exe = read("OPENMT2001_EXE");
            let image = openmt2001::pe::PeImage::parse(&exe).unwrap();
            let board = openmt2001::board::Board::from_v14(&image).unwrap();
            let build = read("OPENMT2001_BUILD_FILE");
            let file = openmt2001::build_file::BuildFile::parse(&build).unwrap();
            let directory = read("OPENMT2001_ARCHIVE_DIR");
            let archive = read("OPENMT2001_ARCHIVE_BIN");
            let index =
                openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
            let parameters = read("OPENMT2001_PARAMETERS");
            let timetable = read("OPENMT2001_TIMETABLE");
            let default = openmt2001::fixtures::path("DEFAULT_SETTINGS");
            let scripts = default.parent().unwrap().parent().unwrap();
            let styles = crate::fresh_city::load_era_styles(
                std::path::Path::new(&openmt2001::fixtures::path("PARAMETERS"))
                    .parent()
                    .unwrap(),
            )
            .unwrap();
            let executable_path = openmt2001::fixtures::path("EXE");
            let names = crate::fresh_city::character_names(
                &image,
                &executable_path
                    .parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .join("US/language/usa"),
            )
            .unwrap();
            let inputs = || Inputs {
                tree_locators: None,
                image: &image,
                board: &board,
                file: &file,
                people: openmt2001::people::PeopleModels::load(&image, &index, &archive).unwrap(),
                vehicle_models: openmt2001::traffic::road::models::Models::from_original(
                    &image, &index, &archive,
                )
                .unwrap(),
                transport_models: openmt2001::traffic::models::Models::from_original(
                    &image, &index, &archive,
                )
                .unwrap(),
                road_routes: read("OPENMT2001_ROAD_ROUTE_TABLE"),
                scripts,
                parameters: std::str::from_utf8(&parameters).unwrap(),
                era_styles: styles.clone(),
                timetable: std::str::from_utf8(&timetable).unwrap(),
                scenario: "SCENARIO1",
                difficulty: 0,
                selected_character: 4,
                profile_name: b"Save fixture",
                character_names: &names,
            };
            let policy = || Policy {
                seed: 0x12345678,
                auxiliary_prior_bytes: [0; 284],
            };

            let assets = CommandAssets {
                image: &image,
                board: &board,
                file: &file,
            };
            let camera = openmt2001::flyby::CameraSample {
                eye: [100., 120., 100.],
                target: [0., 0., 0.],
                up: [0., 1., 0.],
                vertical_fov: 0.7,
            };
            let cameras = crate::save_menu::cameras(None, camera).unwrap();

            let scratch =
                openmt2001::fixtures::ScratchDirectory::new("PLAYER_ALLOCATION_SAVE_TEST");
            let original = if let Some(path) = fixture {
                std::fs::read(path).unwrap()
            } else {
                // Make a native-format input with a held card before another
                // player. This needs original assets, but no private save fixture.
                let mut source = Session::initialize(inputs(), policy()).unwrap();
                assert!(source.roster.manager.players.len() > 1);
                let mut startup_host = crate::live_host::Host::new(camera.eye);
                startup_host.begin_presentation(&source).unwrap();
                startup_host.set_running(true);
                for _ in 0..120 {
                    step(&mut source, &mut startup_host, &assets);
                    if source.world.clock.timing[1] > 0 {
                        break;
                    }
                }
                assert!(
                    source.world.clock.timing[1] > 0,
                    "fresh startup did not reach a running clock"
                );
                drop(startup_host);
                put(&mut source.roster.manager.players[0].bytes, 0x1b8, 71);
                let bytes = source.save_v2(&image, cameras, 1).unwrap();
                let save = SaveFile::parse(&bytes).unwrap();
                assert!(save.auction().unwrap().is_none());
                let end = save
                    .sections
                    .iter()
                    .find(|s| s.tag == extension::TAG)
                    .unwrap()
                    .offset;
                let mut native = bytes[..end].to_vec();
                native.extend_from_slice(&u32::MAX.to_le_bytes());
                native.extend_from_slice(&save.terminator_padding);
                native
            };
            let saved = SaveFile::parse(&original).unwrap();
            let [id, _, _, difficulty] = saved.level_metadata().unwrap();
            let catalog = crate::campaign_store::load_catalog(&image, scripts).unwrap();
            let level = &catalog.levels[catalog.find(id).unwrap()];
            let scenario_path = crate::campaign_store::original_path(
                scripts,
                std::str::from_utf8(level.directory()).unwrap(),
            )
            .unwrap()
            .unwrap();
            let scenario = scenario_path
                .strip_prefix(scripts)
                .unwrap()
                .to_str()
                .unwrap();
            let load_inputs = || {
                let mut input = inputs();
                input.scenario = scenario;
                input.difficulty = i32::try_from(difficulty).unwrap();
                input
            };
            let (mut session, presentation) =
                Session::load_original_with_presentation(load_inputs(), policy(), &original)
                    .unwrap();
            crate::process_dispatch::native_load_completed(&mut session).unwrap();
            let mut host = crate::live_host::Host::new(camera.eye);
            host.begin_presentation(&session).unwrap();
            let (sender, requests) = std::sync::mpsc::channel();
            let presenter = crate::headless::auction_stand_in(requests);
            host.auction_renderer = Some(sender);
            host.set_running(true);
            host.apply_restored_presentation(presentation).unwrap();
            host.activate_saved_auction(&mut session).unwrap();
            let (mut publisher, reader) =
                crate::save_menu::camera_source::channel(session.world.topology.epoch());
            host.install_ui_camera_source(&session, reader).unwrap();
            let mut in_room = false;
            let mut finished = false;
            let mut categories = None;
            let mut auction_category = None;
            let mut bid = false;
            // At every cut use the real UI snapshot/Options/Save As writer.
            for frame in 0..40000 {
                let active_room = host.auction_save_state().is_some_and(|s| s.visible);
                let purchased = auction_category.is_some_and(|category: usize| {
                    let before: &Vec<u8> = categories.as_ref().unwrap();
                    session.world.categories[category][5] != before[category]
                });
                let cut = frame == 0
                    || (active_room && !in_room)
                    || (in_room && !active_room && purchased && !finished);
                if cut {
                    let mode = session.world.clock.timing[5];
                    publisher
                        .publish(openmt2001::camera::bank::Capture::from_records(cameras), 0)
                        .unwrap();
                    host.options(&mut session.world.pause, &mut session.hooks.timers, true)
                        .unwrap();
                    let target = crate::save_menu::Target::NewName(format!("allocation-{frame}"));
                    let path = host
                        .save_selected_from_ui_snapshot(
                            &mut session,
                            &image,
                            &scratch.0,
                            &target,
                            mode,
                        )
                        .unwrap();
                    host.options(&mut session.world.pause, &mut session.hooks.timers, false)
                        .unwrap();
                    let mut bytes = std::fs::read(path).unwrap();
                    let first_references = session
                        .roster
                        .manager
                        .players
                        .iter()
                        .map(|p| p.reference)
                        .collect::<Vec<_>>();
                    for generation in 1..=2 {
                        let saved = SaveFile::parse(&bytes).unwrap();
                        let (mut cold, presentation) = Session::load_original_with_presentation(
                            load_inputs(),
                            policy(),
                            &bytes,
                        )
                        .unwrap();
                        crate::process_dispatch::native_load_completed(&mut cold).unwrap();
                        let metadata = cold
                            .restore_v2_extension_with_image(
                                &saved,
                                &image,
                                crate::compatibility::Mode::Modern,
                            )
                            .unwrap()
                            .unwrap();
                        let mut loaded_host = crate::live_host::Host::new(camera.eye);
                        loaded_host.begin_presentation(&cold).unwrap();
                        let (sender, requests) = std::sync::mpsc::channel();
                        let loaded_presenter = crate::headless::auction_stand_in(requests);
                        loaded_host.auction_renderer = Some(sender);
                        loaded_host.set_running(true);
                        loaded_host
                            .apply_restored_presentation(presentation)
                            .unwrap();
                        loaded_host.activate_saved_auction(&mut cold).unwrap();
                        let retains_auction = metadata.auction.is_some();
                        if let Some(auction) = metadata.auction {
                            let state = auction
                                .apply_with_mode(&mut cold, AuctionLoadMode::ExactContinuation)
                                .unwrap();
                            loaded_host.restore_auction_widgets(state, &cold).unwrap();
                        }
                        assert_eq!(
                            session.roster.manager.players.len(),
                            cold.roster.manager.players.len()
                        );
                        for (live, loaded) in session
                            .roster
                            .manager
                            .players
                            .iter()
                            .zip(&cold.roster.manager.players)
                        {
                            assert_eq!(live.reference, loaded.reference);
                            if retains_auction {
                                assert_eq!(live.bytes, loaded.bytes);
                            } else {
                                // Normal native loads reset AI planning state;
                                // account and common runtime state still agree.
                                assert_eq!(&live.bytes[4..0x220], &loaded.bytes[4..0x220]);
                            }
                            assert_eq!(
                                live.auxiliaries
                                    .iter()
                                    .map(|a| (a.reference, a.bytes))
                                    .collect::<Vec<_>>(),
                                loaded
                                    .auxiliaries
                                    .iter()
                                    .map(|a| (a.reference, a.bytes))
                                    .collect::<Vec<_>>()
                            );
                        }
                        assert_eq!(
                            session
                                .world
                                .ledgers
                                .players
                                .iter()
                                .map(|p| p.cash.to_bits())
                                .collect::<Vec<_>>(),
                            cold.world
                                .ledgers
                                .players
                                .iter()
                                .map(|p| p.cash.to_bits())
                                .collect::<Vec<_>>()
                        );
                        assert_eq!(
                            session
                                .world
                                .categories
                                .iter()
                                .map(|c| c[5])
                                .collect::<Vec<_>>(),
                            cold.world
                                .categories
                                .iter()
                                .map(|c| c[5])
                                .collect::<Vec<_>>()
                        );
                        assert_eq!(
                            session.world.auction.controller.reference,
                            cold.world.auction.controller.reference
                        );
                        assert_eq!(
                            session.world.auction.controller.active_count,
                            cold.world.auction.controller.active_count
                        );
                        assert_eq!(
                            session.world.auction.controller.record,
                            cold.world.auction.controller.record
                        );
                        assert_eq!(
                            format!("{:?}", host.auction_save_state()),
                            format!("{:?}", loaded_host.auction_save_state())
                        );
                        assert_eq!(
                            first_references,
                            cold.roster
                                .manager
                                .players
                                .iter()
                                .map(|p| p.reference)
                                .collect::<Vec<_>>(),
                            "generation {generation} player identities"
                        );
                        let ext = extension::Extension::parse(&saved).unwrap().unwrap();
                        let arena_end = word(ext.required(3).unwrap(), 32);
                        assert_eq!(
                            session.allocation_next, arena_end,
                            "control cursor at generation {generation}"
                        );
                        assert_eq!(
                            cold.allocation_next, arena_end,
                            "loaded cursor at generation {generation}"
                        );
                        let mut second_publisher = None;
                        if generation == 1 {
                            let (mut publisher, reader) = crate::save_menu::camera_source::channel(
                                cold.world.topology.epoch(),
                            );
                            loaded_host.install_ui_camera_source(&cold, reader).unwrap();
                            publisher
                                .publish(
                                    openmt2001::camera::bank::Capture::from_records(cameras),
                                    0,
                                )
                                .unwrap();
                            loaded_host
                                .options(&mut cold.world.pause, &mut cold.hooks.timers, true)
                                .unwrap();
                            let target = crate::save_menu::Target::NewName(format!(
                                "allocation-{frame}-generation2"
                            ));
                            let mode = cold.world.clock.timing[5];
                            let path = loaded_host
                                .save_selected_from_ui_snapshot(
                                    &mut cold, &image, &scratch.0, &target, mode,
                                )
                                .unwrap();
                            loaded_host
                                .options(&mut cold.world.pause, &mut cold.hooks.timers, false)
                                .unwrap();
                            bytes = std::fs::read(path).unwrap();
                            second_publisher = Some(publisher);
                        } else {
                            // Advance both real message arenas through a new local
                            // passive inbox message, rather than normalizing cursors.
                            let live = allocate_passive_message(&mut session);
                            let resumed = allocate_passive_message(&mut cold);
                            assert_eq!(live, arena_end);
                            assert_eq!(live, resumed, "next inbox allocation after reload");
                            assert_eq!(session.allocation_next, arena_end + 48);
                            assert_eq!(cold.allocation_next, session.allocation_next);
                        }
                        let tick = cold.world.clock.timing[0];
                        for _ in 0..10000 {
                            step(&mut cold, &mut loaded_host, &assets);
                            if cold.world.clock.timing[0].wrapping_sub(tick) >= 30 {
                                break;
                            }
                        }
                        assert!(
                            cold.world.clock.timing[0].wrapping_sub(tick) >= 30,
                            "loaded Host did not continue through 30 logic ticks"
                        );
                        drop(loaded_host);
                        drop(second_publisher);
                        loaded_presenter.join().unwrap();
                    }
                    if active_room {
                        in_room = true;
                        auction_category =
                            Some(word(&session.world.auction.controller.record, 4) as usize);
                        categories = Some(
                            session
                                .world
                                .categories
                                .iter()
                                .map(|c| c[5])
                                .collect::<Vec<_>>(),
                        );
                    } else if in_room {
                        finished = true;
                        let category = auction_category.unwrap();
                        assert_ne!(
                            categories.as_ref().unwrap()[category],
                            session.world.categories[category][5],
                            "auctioned property must transfer before the final cut"
                        );
                        break;
                    }
                }
                // One ordinary human bid gives the round a buyer even if
                // every opponent passes. The save cut above still precedes it.
                if in_room
                    && !bid
                    && host.auction_save_state().is_some_and(|state| {
                        state.visible && state.controls.buttons_enabled & 1 != 0
                    })
                {
                    host.auction_button(&mut session, &assets, 0).unwrap();
                    bid = true;
                }
                step(&mut session, &mut host, &assets);
            }
            assert!(
                in_room && finished,
                "auction did not open and finish: room={in_room}, finished={finished}, clock={:?}",
                session.world.clock.timing
            );
            drop(host);
            presenter.join().unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
}

fn step(
    session: &mut Session<'_>,
    host: &mut crate::live_host::Host,
    assets: &crate::fresh_city::CommandAssets<'_, '_>,
) {
    host.frame(session, assets, 40);
    assert!(host.failure.is_none(), "{:?}", host.failure);
    for prompt in host.take_prompts(session) {
        if let Some(dialog) = prompt.dialog {
            host.human_dialog_reply(
                session,
                assets,
                crate::human_dialog::Reply {
                    callback: dialog.callback,
                    context: dialog.context,
                    button: if dialog.button_count == 2 { 1 } else { 0 },
                },
            )
            .unwrap();
        } else {
            session
                .dispatch_session_event(
                    "InterfacePromptDismiss",
                    prompt.dismissal_id as i32,
                    assets,
                    true,
                )
                .unwrap();
        }
    }
}

fn allocate_passive_message(session: &mut Session<'_>) -> u32 {
    let slot = session
        .roster
        .manager
        .players
        .iter()
        .position(|p| p.reference == session.roster.status.current_player)
        .unwrap();
    let mut messages = openmt2001::player_messages::Context {
        arena: openmt2001::player_messages::Arena {
            next: session.allocation_next,
        },
        current_player: session.roster.status.current_player,
        network: [false; 2],
        prior: [0; 48],
    };
    assert!(
        messages
            .produce(
                [slot as i32, -1, 0x25, 0, 0, 0, 0, -999],
                &mut session.roster.manager,
                |_, _| panic!("passive message must enter the local inbox")
            )
            .unwrap()
    );
    session.allocation_next = messages.arena.next;
    session.roster.manager.players[slot]
        .auxiliaries
        .last()
        .unwrap()
        .reference
}

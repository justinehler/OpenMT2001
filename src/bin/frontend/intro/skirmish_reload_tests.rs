use super::*;
use openmt2001::{
    fixtures,
    skirmish::roster::{Kind, Participant},
};

fn on_large_stack(body: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(body)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
#[ignore = "requires original v1.4 assets/scripts and the retained SKIRMISH_SAVE fixture"]
fn retained_skirmish_menu_reload() {
    on_large_stack(|| {
        let root = fixtures::ScratchDirectory::new("SKIRMISH_RELOAD");
        let inputs = camera_producer_live_tests::inputs(root.0.clone());
        let mut bytes = fs::read(fixtures::path("SKIRMISH_SAVE")).unwrap();
        let image = inputs.image().unwrap();
        let camera = fresh_city_camera().0;
        let cameras = crate::save_menu::cameras(None, camera).unwrap();
        for round in 0..2 {
            let path = root.0.join(format!("retained-{round}.sav"));
            fs::write(&path, &bytes).unwrap();
            let save = openmt2001::save::SaveFile::parse(&bytes).unwrap();
            let clock = save.clock().unwrap();
            let metadata = save.level_metadata().unwrap();
            let players = save.players().unwrap();
            let (loaded, mut session) = inputs
                .saved_preview(&path, camera, &mut SnapshotCache::default())
                .unwrap();
            drop(loaded);
            assert_eq!(session.catalog.selected_level().unwrap().id(), metadata[0]);
            assert_eq!(session.difficulty as u32, metadata[3]);
            assert_eq!(session.world.clock.calendar, clock.calendar);
            assert_eq!(session.world.clock.timing[0], clock.timing[0]);
            assert_eq!(
                session.world.objective.to_bytes(),
                save.scenario_objective().unwrap().to_bytes()
            );
            assert_eq!(session.roster.manager.players.len(), players.len());
            for (slot, player) in players.iter().enumerate() {
                assert_eq!(session.saved_player_metadata[slot], *player.metadata);
                assert_eq!(session.world.ledgers.players[slot].cash, player.cash());
            }
            for (index, category) in session.world.categories.iter().enumerate() {
                assert_eq!(category[5], save.category_owner(index).unwrap());
            }
            assert!(session.network_command_timer.is_none());
            bytes = session.save_v2(&image, cameras, 1).unwrap();
        }
    });
}

#[test]
#[ignore = "requires original v1.4 assets/scripts; offline objective/map save and two menu reloads"]
fn every_skirmish_objective_two_maps_menu_reload() {
    on_large_stack(|| {
        let root = fixtures::ScratchDirectory::new("SKIRMISH_RELOAD");
        let inputs = camera_producer_live_tests::inputs(root.0.clone());
        let camera = fresh_city_camera().0;
        let image = inputs.image().unwrap();
        let scripts = inputs.maps.parent().unwrap();
        let catalog = crate::campaign_store::load_catalog(&image, scripts).unwrap();
        let options = openmt2001::skirmish::Options::from_pe(&image).unwrap();
        let profile = crate::campaign_store::profile_path(&root.0, b"Reload player");
        crate::campaign_store::save_progress(&catalog, &profile).unwrap();
        let save_root = crate::save_menu::selected_profile_root(&root.0, b"Reload player");
        let cameras = crate::save_menu::cameras(None, camera).unwrap();
        assert_eq!(
            catalog
                .levels
                .iter()
                .filter(|level| !level.single_player())
                .count(),
            options.rules().len()
        );
        for (index, level) in catalog
            .levels
            .iter()
            .filter(|level| !level.single_player())
            .enumerate()
        {
            let kind = openmt2001::level_script::objective_selection::evaluate_setup(
                &image,
                level,
                &fs::read(
                    crate::campaign_store::original_path(
                        scripts,
                        &format!(
                            "{}/hub.lua",
                            std::str::from_utf8(level.directory()).unwrap()
                        ),
                    )
                    .unwrap()
                    .unwrap(),
                )
                .unwrap(),
            )
            .unwrap()
            .kind;
            let rule = options
                .rules()
                .iter()
                .find(|rule| rule.kind == kind)
                .unwrap();
            let target = rule.initial.clamp(rule.minimum, rule.maximum) as f32;
            for map in ["empty.lua", "goodspread.lua"] {
                let difficulty = (index % 3) as i32;
                let request = crate::menu::skirmish_route::Request {
                    catalog: catalog.clone(),
                    save_root: save_root.clone(),
                    launch: crate::fresh_city::SkirmishLaunch {
                        level_id: level.id(),
                        directory: std::str::from_utf8(level.directory()).unwrap().to_owned(),
                        map: map.into(),
                        objective_kind: kind,
                        target,
                        difficulty,
                        participants: vec![
                            Participant {
                                kind: Kind::Human,
                                token: Some(4),
                                name: b"Reload player".to_vec(),
                                ready: true,
                                difficulty: 2,
                            },
                            Participant {
                                kind: Kind::Ai,
                                token: Some(1),
                                name: b"Reload opponent".to_vec(),
                                ready: true,
                                difficulty: 0,
                            },
                        ],
                    },
                };
                let (loaded, mut session) = inputs
                    .fresh_skirmish(request, camera, &mut SnapshotCache::default())
                    .unwrap();
                drop(loaded);
                // Unequal authored balances and ownership ensure restore cannot
                // silently substitute a freshly initialized city.
                session.world.ledgers.players[0].cash += 17.;
                session.world.ledgers.players[1].cash += 29.;
                session.world.player_money = session.world.ledgers.players[0].cash;
                session.world.city.categories[0][5] = 1;
                session.world.ledgers.players[0].owned_categories[0] = 1;
                // A noninitial, internally consistent date and total tick.
                session.world.clock.calendar = [17, 4, 0, 113, 4];
                session.world.clock.timing[..4].copy_from_slice(&[7173, 7173, 173, 10798]);
                let metadata = session.saved_player_metadata;
                let objective = session.world.objective.to_bytes();
                let map_identity = session.skirmish_map.clone();
                let calendar = session.world.clock.calendar;
                let timing = session.world.clock.timing;
                let cash = session
                    .world
                    .ledgers
                    .players
                    .iter()
                    .map(|player| player.cash)
                    .collect::<Vec<_>>();
                let owners = session
                    .world
                    .city
                    .categories
                    .iter()
                    .map(|row| row[5])
                    .collect::<Vec<_>>();
                for round in 0..2 {
                    let bytes = session.save_v2(&image, cameras, 1).unwrap();
                    let path = root.0.join(format!("reload-{index}-{map}-{round}.sav"));
                    fs::write(&path, &bytes).unwrap();
                    drop(session);
                    let (loaded, resumed) = inputs
                        .saved_preview_with_selection(
                            &path,
                            camera,
                            &mut SnapshotCache::default(),
                            Some(Some(&save_root)),
                        )
                        .unwrap_or_else(|error| {
                            panic!("level {} map {map} reload {round}: {error}", level.id())
                        });
                    drop(loaded);
                    assert_eq!(resumed.catalog.selected_level().unwrap().id(), level.id());
                    assert_eq!(
                        resumed.catalog.selected_level().unwrap().objective_target(),
                        target
                    );
                    assert_eq!(resumed.campaign_profile.as_ref(), Some(&profile));
                    assert_eq!(resumed.world.objective.to_bytes(), objective);
                    assert_eq!(resumed.difficulty, difficulty as usize);
                    assert_eq!(resumed.saved_player_metadata, metadata);
                    assert_eq!(resumed.roster.manager.players.len(), 2);
                    assert_eq!(resumed.roster.status.ai_count, 1);
                    assert_eq!(resumed.skirmish_map, map_identity);
                    assert_eq!(resumed.world.clock.calendar, calendar);
                    assert_eq!(resumed.world.clock.timing[0], timing[0]);
                    assert_eq!(
                        resumed
                            .world
                            .ledgers
                            .players
                            .iter()
                            .map(|player| player.cash)
                            .collect::<Vec<_>>(),
                        cash
                    );
                    assert_eq!(
                        resumed
                            .world
                            .city
                            .categories
                            .iter()
                            .map(|row| row[5])
                            .collect::<Vec<_>>(),
                        owners
                    );
                    assert!(resumed.network_command_timer.is_none());
                    session = resumed;
                }
                check_restored_objective_can_finish(&inputs, &mut session, camera);
                eprintln!(
                    "restored level {} objective {kind}, map {map}, difficulty {difficulty}, twice",
                    level.id()
                );
            }
        }
    });
}

fn check_restored_objective_can_finish(
    inputs: &SceneInputs,
    session: &mut crate::fresh_city::Session<'_>,
    camera: CameraSample,
) {
    use openmt2001::{
        live_commands::Command,
        objective_tick::{Controls, Event},
    };
    let image = inputs.image().unwrap();
    let board = inputs.styled_board(&image).unwrap();
    let file = openmt2001::build_file::BuildFile::parse(&inputs.build_file).unwrap();
    let assets = crate::fresh_city::CommandAssets {
        image: &image,
        board: &board,
        file: &file,
    };
    // Exercise the restored objective's last-survivor branch through the same
    // evaluator as the periodic live tick, then its actual delayed result path.
    session.roster.manager.players[1].bytes[0x10] = 0;
    let mut outcome = None;
    session
        .roster
        .evaluate_objective(
            &mut session.world.city,
            &image,
            0x591318,
            &mut Controls {
                network_enabled: false,
                network_override: false,
                mode: 1,
                year: session.world.clock.calendar[2],
                day: session.world.clock.calendar[1],
            },
            |event, _, _, _| {
                if let Event::Outcome { winner, reason } = event {
                    outcome = Some((winner, reason));
                }
                Ok(())
            },
        )
        .unwrap();
    if session.world.objective.kind == 0 {
        assert_eq!(
            outcome, None,
            "unlimited play stays open-ended after reload"
        );
        return;
    }
    let (player, reason) =
        outcome.expect("restored objective did not resolve its surviving player");
    assert_eq!(player, 0);
    session
        .submit_command(Command::OutcomeNotice { player, reason }, &assets, |_| {
            Ok(())
        })
        .unwrap();
    let mut host = crate::live_host::Host::new(camera.eye);
    host.set_running(true);
    let mut dialog = None;
    for _ in 0..40 {
        host.frame(session, &assets, 40);
        assert!(host.failure.is_none(), "{:?}", host.failure);
        dialog = host
            .take_prompts(session)
            .into_iter()
            .find_map(|request| request.dialog.filter(|dialog| dialog.callback == 0x48b490));
        if dialog.is_some() {
            break;
        }
    }
    let dialog = dialog.expect("restored objective did not reach its result dialog");
    host.human_dialog_reply(
        session,
        &assets,
        openmt2001::human_dialog::Reply {
            callback: dialog.callback,
            context: dialog.context,
            button: 0,
        },
    )
    .unwrap();
    assert_eq!(
        host.result_sequence(),
        Some(openmt2001::outcome_notice::Sequence::Win)
    );
    host.dispatch_result_event(session, &assets, "FlybyEnded")
        .unwrap();
    host.dispatch_result_event(session, &assets, "CutSceneEnded")
        .unwrap();
    assert_eq!(
        host.complete_result_sequence(session).unwrap(),
        openmt2001::outcome_notice::Sequence::Win
    );
}

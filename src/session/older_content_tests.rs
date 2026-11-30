//! Mixed-input diagnostics until the older executable adapter is available.
//! Configure OLDER_CONTENT_V10_ROOT / V12_ROOT / V13_ROOT to installed roots.
//! EXE remains the common executable fixture; archives/models are shared.
use super::*;
use crate::{fixtures, outcome_notice::Sequence};
use std::fs;

fn short_policy() -> tick::Policy {
    use crate::{hourly, scheduler};
    tick::Policy {
        scheduler: scheduler::Controls {
            iterations: 1,
            abort: false,
            alternate_script_active: false,
            network_enabled: false,
            network_override: false,
            deadline: u32::MAX,
            gate_32: false,
            gate_32_offset: false,
            before_six_sound: 0,
        },
        calendar: crate::clock::Controls {
            years_per_day: 0,
            suppress_rollover_query: false,
            rollover_events_enabled: false,
            autosave_disabled: true,
        },
        hourly: hourly::Controls {
            suppressed: false,
            world_mode: 1,
            before_six_sound: 0,
            network_enabled: false,
            network_override: false,
        },
        camera: [0., 20., 0.],
        distance_disabled: false,
        notifications: false,
        effect_model: 0,
        market_share_prior: [0.; 6],
        player_message_prior: [0; 48],
        ai_event_gate: false,
    }
}
fn exercise(root_key: &'static str) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let root = fixtures::path(root_key);
            let read = |key| fs::read(fixtures::path(key)).unwrap();
            let executable = read("EXE");
            let archive = read("ARCHIVE_BIN");
            let directory = read("ARCHIVE_DIR");
            let build = read("BUILD_FILE");
            let image = crate::pe::PeImage::parse(&executable).unwrap();
            let board = crate::board::Board::from_v14(&image).unwrap();
            let file = crate::build_file::BuildFile::parse(&build).unwrap();
            let index =
                crate::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
            let scripts = root.join("scripts");
            let parameters_root = root.join("parameters");
            let parameters = fs::read_to_string(parameters_root.join("parameter.prm")).unwrap();
            let timetable = fs::read_to_string(parameters_root.join("timetable.prm")).unwrap();
            let language = root.join("US/language/usa");
            let names = character_names(&image, &language).unwrap();
            let mut packed =
                crate::packed_language::PackedLanguage::load(&language.join("tycoon")).unwrap();
            let board_language = crate::packed_language::PackedLanguage::load(
                &root.join("Standard/fonts/board/usa/tycoon"),
            )
            .unwrap();
            packed.overlay(2242, &board_language).unwrap();
            assert!(
                !packed
                    .row(packed.row_count() as u32 + 20)
                    .unwrap()
                    .is_empty()
            );
            let style =
                crate::board_style::Style::load(&image, &root.join("Standard/fonts/board/usa"))
                    .unwrap();
            let assets = CommandAssets {
                image: &image,
                board: &board,
                file: &file,
            };
            let inputs = |scenario| Inputs {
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
                parameters: &parameters,
                era_styles: load_era_styles(&parameters_root).unwrap(),
                timetable: &timetable,
                scenario,
                difficulty: 1,
                selected_character: 4,
                profile_name: b"Content fixture",
                character_names: &names,
            };
            let policy = || Policy {
                seed: 0x12345678,
                auxiliary_prior_bytes: [0; 0x11c],
            };
            let process = || crate::process_runtime::startup(&executable, "").unwrap().0;
            let catalog = crate::campaign_store::load_catalog(&image, &scripts).unwrap();
            let scratch = fixtures::ScratchDirectory::new("OLDER_CONTENT_START");
            // No executable from the older install is consumed in these diagnostics.
            for scenario in ["SCENARIO3", "sandbox"] {
                if catalog.find_directory(scenario.as_bytes()).is_none() {
                    assert_eq!(scenario, "sandbox");
                    continue;
                }
                let mut session =
                    Session::initialize_campaign_with_style_and_compatibility_in_process(
                        inputs(scenario),
                        policy(),
                        catalog.clone(),
                        scratch.0.join("profile.lua"),
                        &style,
                        crate::compatibility::Mode::StrictV14,
                        Some(process()),
                    )
                    .unwrap();
                assert!(session.world.ledgers.residents.active_count > 0);
                let mut ticks = short_policy();
                for _ in 0..25 {
                    session
                        .advance_session(&assets, &mut ticks, |_, _| Ok(0))
                        .unwrap();
                }
                assert_eq!(session.world.clock.timing[0], 25);
                assert_eq!(
                    session.world.settings.selected_income().multiplier,
                    crate::economy::OwnerIncomeSettings::original_hub(1)
                        .unwrap()
                        .multiplier
                );
                if scenario == "SCENARIO3" {
                    session
                        .begin_result_sequence(Sequence::Win, (0, 1), &assets)
                        .unwrap();
                    session
                        .dispatch_result_event("FlybyEnded", &assets)
                        .unwrap();
                    assert!(session.result_presentation().unwrap().has_title());
                    session
                        .dispatch_result_event("CutSceneEnded", &assets)
                        .unwrap();
                    assert!(
                        session
                            .result_presentation()
                            .unwrap()
                            .end_requested
                            .is_some()
                    );
                }
            }
            let net = &catalog.levels[catalog.find(300001).unwrap()];
            let scenario = std::str::from_utf8(net.directory()).unwrap();
            use crate::skirmish::roster::{Kind, Participant};
            let launch = SkirmishLaunch {
                level_id: net.id(),
                directory: scenario.into(),
                map: "empty.lua".into(),
                objective_kind: 6,
                target: 3500.,
                difficulty: 1,
                participants: [Kind::Human, Kind::Ai]
                    .into_iter()
                    .enumerate()
                    .map(|(i, kind)| Participant {
                        kind,
                        token: Some(i),
                        name: format!("Player {i}").into_bytes(),
                        ready: true,
                        difficulty: 1,
                    })
                    .collect(),
            };
            let mut session = Session::initialize_skirmish_with_style_in_process(
                inputs(scenario),
                policy(),
                catalog.clone(),
                launch,
                Some(scratch.0.join("net.lua")),
                &style,
                Some(process()),
            )
            .unwrap();
            assert!(session.world.ledgers.residents.active_count > 0);
            let mut ticks = short_policy();
            for _ in 0..25 {
                session
                    .advance_session(&assets, &mut ticks, |_, _| Ok(0))
                    .unwrap();
            }
            assert_eq!(session.world.clock.timing[0], 25);
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
#[ignore = "requires OLDER_CONTENT_V10_ROOT and common executable/archive fixtures"]
fn older_content_disc_mixed_start_campaign_net_and_result() {
    exercise("OLDER_CONTENT_V10_ROOT");
}
#[test]
#[ignore = "requires OLDER_CONTENT_V12_ROOT and common executable/archive fixtures"]
fn older_content_v12_mixed_start_campaign_sandbox_net_and_result() {
    exercise("OLDER_CONTENT_V12_ROOT");
}
#[test]
#[ignore = "requires OLDER_CONTENT_V13_ROOT and common executable/archive fixtures"]
fn older_content_v13_mixed_start_campaign_sandbox_net_and_result() {
    exercise("OLDER_CONTENT_V13_ROOT");
}

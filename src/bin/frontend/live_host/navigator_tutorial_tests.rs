//! Supplied-content tutorial admission through the live navigator transport.
use super::*;

fn exercise(executable_key: &'static str, root_key: Option<&'static str>, tap: bool) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let _warnings = openmt2001::lua4::deny_warnings();
            use openmt2001::{archive::ArchiveIndex, build_file::BuildFile, fixtures, pe::PeImage};
            let read = |key| std::fs::read(fixtures::path(key)).unwrap();
            let executable = read(executable_key);
            let archive = read("ARCHIVE_BIN");
            let directory = read("ARCHIVE_DIR");
            let build = read("BUILD_FILE");
            let image = PeImage::parse(&executable).unwrap();
            let board = openmt2001::board::Board::from_v14(&image).unwrap();
            let file = BuildFile::parse(&build).unwrap();
            let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
            let scripts = root_key.map_or_else(
                || fixtures::path("EXE").parent().unwrap().join("scripts"),
                |key| fixtures::path(key).join("scripts"),
            );
            let parameters_root = root_key.map_or_else(
                || fixtures::path("PARAMETERS").parent().unwrap().to_path_buf(),
                |key| fixtures::path(key).join("parameters"),
            );
            let parameters =
                std::fs::read_to_string(parameters_root.join("parameter.prm")).unwrap();
            let timetable = std::fs::read_to_string(parameters_root.join("timetable.prm")).unwrap();
            let names = std::array::from_fn(|_| Vec::new());
            let scratch = fixtures::ScratchDirectory::new("NAVIGATOR_TUTORIAL");
            let catalog = openmt2001::campaign_store::load_catalog(&image, &scripts).unwrap();
            let mut session = Session::initialize_campaign(
                openmt2001::session::Inputs {
                    tree_locators: None,
                    image: &image,
                    board: &board,
                    file: &file,
                    people: openmt2001::people::PeopleModels::load(&image, &index, &archive)
                        .unwrap(),
                    vehicle_models: openmt2001::traffic::road::models::Models::from_original(
                        &image, &index, &archive,
                    )
                    .unwrap(),
                    transport_models: openmt2001::traffic::models::Models::from_original(
                        &image, &index, &archive,
                    )
                    .unwrap(),
                    road_routes: read("ROAD_ROUTE_TABLE"),
                    scripts: &scripts,
                    parameters: &parameters,
                    era_styles: openmt2001::session::load_era_styles(&parameters_root).unwrap(),
                    timetable: &timetable,
                    scenario: "TUTORIAL1",
                    difficulty: 0,
                    selected_character: 4,
                    profile_name: b"Navigator lesson",
                    character_names: &names,
                },
                openmt2001::session::Policy {
                    seed: 0x12345678,
                    auxiliary_prior_bytes: [0; 0x11c],
                },
                catalog,
                scratch.0.join("profile.lua"),
            )
            .unwrap();
            let assets = CommandAssets {
                image: &image,
                board: &board,
                file: &file,
            };
            let mut host = Host::new([0.; 3]);
            host.frame(&mut session, &assets, 0);
            assert!(host.failure.is_none(), "{:?}", host.failure);
            for context in 2..=5 {
                host.human_dialog_reply(
                    &mut session,
                    &assets,
                    openmt2001::human_dialog::Reply {
                        callback: 0,
                        context,
                        button: 0,
                    },
                )
                .unwrap();
            }
            assert_eq!(host.prompt_state.request().unwrap().dismissal_id, 6);
            assert!(host.tutorial_enabled_controls.contains(&103));
            let (worker, ui) = navigator_input::channel();
            let pointer = navigator_input::Pointer {
                armed: true,
                category: Some(7),
                modal_secondary: false,
            };
            ui.publish(pointer).unwrap();
            if tap {
                ui.release(pointer).unwrap();
            }
            host.navigator_input = Some(worker);
            // Holds first arm. A retained tap dispatches on its first pass,
            // after the UI receipt consumer below has started.
            if !tap {
                host.navigator_pointer_passes(&mut session, &assets)
                    .unwrap();
            }
            std::thread::scope(|scope| {
                let reply = scope.spawn(move || {
                    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
                    loop {
                        if let Ok(request) = ui.try_recv() {
                            assert_eq!(request.category, 7);
                            assert!(!request.enabled.contains(&103));
                            assert_eq!(request.prompts.request().unwrap().dismissal_id, 7);
                            request.reply.send(Ok(())).unwrap();
                            break;
                        }
                        assert!(std::time::Instant::now() < until, "no navigator selection");
                        std::thread::yield_now();
                    }
                });
                host.navigator_pointer_passes(&mut session, &assets)
                    .unwrap();
                reply.join().unwrap();
            });
            assert_eq!(host.prompt_state.request().unwrap().dismissal_id, 7);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
#[ignore = "requires supplied 1.0 executable and installed scripts"]
fn original_tutorial_one_minimap_v10() {
    for tap in [false, true] {
        exercise("EXE_10", Some("OLDER_CONTENT_V10_ROOT"), tap);
    }
}
#[test]
#[ignore = "requires supplied 1.2 executable and installed scripts"]
fn original_tutorial_one_minimap_v12() {
    for tap in [false, true] {
        exercise("EXE_12", Some("OLDER_CONTENT_V12_ROOT"), tap);
    }
}
#[test]
#[ignore = "requires supplied 1.3 executable and installed scripts"]
fn original_tutorial_one_minimap_v13() {
    for tap in [false, true] {
        exercise("EXE_13", Some("OLDER_CONTENT_V13_ROOT"), tap);
    }
}
#[test]
#[ignore = "requires supplied 1.4 executable and installed scripts"]
fn original_tutorial_one_minimap_v14() {
    for tap in [false, true] {
        exercise("EXE", None, tap);
    }
}

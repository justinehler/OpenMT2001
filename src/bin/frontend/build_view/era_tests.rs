use super::*;
use openmt2001::session::{Inputs, Policy, Session};

#[test]
#[ignore = "requires original assets and the private developed 2010 save; CPU only"]
fn developed_2010_save_opens_planner_with_retained_styles() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(developed_2010_planner)
        .unwrap()
        .join()
        .unwrap();
}

fn developed_2010_planner() {
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let executable = read("EXE");
    let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
    let board = openmt2001::board::Board::from_v14(&image).unwrap();
    let built = read("BUILD_FILE");
    let file = openmt2001::build_file::BuildFile::parse(&built).unwrap();
    let archive = read("ARCHIVE_BIN");
    let directory = read("ARCHIVE_DIR");
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameters = read("PARAMETERS");
    let timetable = read("TIMETABLE");
    let parameter_path = openmt2001::fixtures::path("PARAMETERS");
    let parameter_root = parameter_path.parent().unwrap();
    let installer = parameter_root.parent().unwrap();
    let scripts = openmt2001::fixtures::path("EXE")
        .parent()
        .unwrap()
        .join("scripts");
    let saved = read("DEVELOPED_2010_SAVE");
    let metadata = openmt2001::save::read_level_metadata(&saved).unwrap();
    let catalog = openmt2001::campaign_store::load_catalog(&image, &scripts).unwrap();
    let level = &catalog.levels[catalog.find(metadata[0]).unwrap()];
    let scenario_path = openmt2001::campaign_store::original_path(
        &scripts,
        std::str::from_utf8(level.directory()).unwrap(),
    )
    .unwrap()
    .unwrap();
    let scenario = scenario_path
        .strip_prefix(&scripts)
        .unwrap()
        .to_str()
        .unwrap();
    let styles = openmt2001::session::load_era_styles(parameter_root).unwrap();
    let expected = styles[7].qualities.clone();
    assert!(!parameter_root.join("2010.prm").exists());
    let names = std::array::from_fn(|_| Vec::new());
    let mut session = Session::load_original(
        Inputs {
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
            road_routes: read("ROAD_ROUTE_TABLE"),
            scripts: &scripts,
            parameters: std::str::from_utf8(&parameters).unwrap(),
            era_styles: styles,
            timetable: std::str::from_utf8(&timetable).unwrap(),
            scenario,
            difficulty: metadata[3] as i32,
            selected_character: 4,
            profile_name: b"Planner test",
            character_names: &names,
        },
        Policy {
            seed: 0x12345678,
            auxiliary_prior_bytes: [0; 0x11c],
        },
        &saved,
    )
    .unwrap();
    assert_eq!(session.world.clock.calendar[2], 8);
    assert_eq!(session.building_styles.qualities, expected);
    let assets = Assets::load(&index, &archive, installer, &[], &executable).unwrap();
    let category = board
        .blocks
        .iter()
        .find(|b| b.name == "INDIANA_AVENUE")
        .unwrap()
        .id;
    let context = Context::from_session(&session, category).unwrap();
    // The save can retain a pending auction; that independent continuation is
    // covered by the live check. This CPU test inspects the planner's styles.
    let state = assets.open(context).unwrap();
    assert_eq!(state.styles.qualities, expected);
    assert!(!state.type_businesses[0].is_empty());
    // Exercise the worker's placement RNG with the same late-era style counts.
    let mut host = crate::live_host::Host::new([0.; 3]);
    let command_assets = openmt2001::session::CommandAssets {
        image: &image,
        board: &board,
        file: &file,
    };
    let choices = host
        .complete_build_drag(&mut session, &command_assets)
        .unwrap();
    for (choice, variants) in choices.into_iter().zip(&expected) {
        assert!((0..variants.len() as i32).contains(&choice));
    }
}

use openmt2001::session::{CommandAssets, Inputs, Policy, Session};
fn put(row: &mut [u8], at: usize, value: u32) {
    row[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn with_session(test: impl FnOnce(&mut Session<'_>, &CommandAssets<'_, '_>)) {
    let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
    let executable = read("EXE");
    let directory = read("ARCHIVE_DIR");
    let archive = read("ARCHIVE_BIN");
    let build = read("BUILD_FILE");
    let parameters = read("PARAMETERS");
    let timetable = read("TIMETABLE");
    let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
    let board = openmt2001::board::Board::from_v14(&image).unwrap();
    let file = openmt2001::build_file::BuildFile::parse(&build).unwrap();
    let index = openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let default = openmt2001::fixtures::path("DEFAULT_SETTINGS");
    let scripts = default.parent().unwrap().parent().unwrap();
    let exe = openmt2001::fixtures::path("EXE");
    let language = exe
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("US/language/usa");
    let names = openmt2001::session::character_names(&image, &language).unwrap();
    let mut session = Session::initialize(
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
            scripts,
            parameters: std::str::from_utf8(&parameters).unwrap(),
            era_styles: openmt2001::session::load_era_styles(
                openmt2001::fixtures::path("PARAMETERS").parent().unwrap(),
            )
            .unwrap(),
            timetable: std::str::from_utf8(&timetable).unwrap(),
            scenario: "SCENARIO1",
            difficulty: 0,
            selected_character: 4,
            profile_name: b"Account feedback test",
            character_names: &names,
        },
        Policy {
            seed: 0x12345678,
            auxiliary_prior_bytes: [0; 0x11c],
        },
    )
    .unwrap();
    session.roster.status.current_player = session.roster.manager.players[0].reference;
    session.world.pause.bytes = [0; 9];
    let assets = CommandAssets {
        image: &image,
        board: &board,
        file: &file,
    };
    test(&mut session, &assets);
}

#[test]
#[ignore = "requires supplied session assets; valuation and funds are invented"]
fn property_offer_submits_an_assigned_minimum_above_the_spinner_maximum() {
    with_session(|session, assets| {
        let category = 0;
        let row = &mut session.world.city.categories[category];
        row[5] = 0;
        row[0x6c] = 0;
        row[0x74] = 1;
        put(row, 0x84, 10000f32.to_bits());
        let inspection = session
            .inspect_property_offer(category as u32, None, assets)
            .unwrap();
        assert!(inspection.panel.minimum > inspection.panel.maximum);
        let amount = inspection.panel.amount;
        assert_eq!(amount, inspection.panel.minimum);
        session.world.city.ledgers.players[0].cash = amount * 2.;
        let submitted = session
            .submit_property_offer_panel(category as u32, inspection.panel, assets, |_| Ok(()))
            .unwrap();
        assert!(submitted.submitted);
        assert_eq!(submitted.panel.amount, amount);
    });
}

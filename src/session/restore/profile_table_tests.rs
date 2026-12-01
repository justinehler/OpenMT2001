//! The character profile table after a load, against the original's memory.
use super::{CommandAssets, Inputs, Policy, Session};
use crate::save::SaveFile;

const PROFILE: usize = 0x650;
/// Trait bytes the original's static constructor gives a default. The engine
/// does not model that default (nothing in it reads these bytes), so they are
/// not compared.
const UNMODELLED_TRAITS: std::ops::Range<usize> = 0x30..0x36;

#[test]
#[ignore = "requires original game files, a save and the original's profile table after loading it"]
fn loaded_character_profiles_match_original_memory() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(compare)
        .unwrap()
        .join()
        .unwrap();
}

fn compare() {
    let read = |name: &str| std::fs::read(crate::fixtures::path(name)).unwrap();
    let text = |name: &str| String::from_utf8(read(name)).unwrap();
    // The original's table, read after the load and before its first tick.
    let native = read("NATIVE_PROFILE_TABLE_LOAD");
    let saved = read("PROFILE_TABLE_LOAD_SAVE");

    let exe = read("EXE");
    let image = crate::pe::PeImage::parse(&exe).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let build = read("BUILD_FILE");
    let file = crate::build_file::BuildFile::parse(&build).unwrap();
    let directory = read("ARCHIVE_DIR");
    let archive = read("ARCHIVE_BIN");
    let index = crate::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameters = text("PARAMETERS");
    let timetable = text("TIMETABLE");
    let default = crate::fixtures::path("DEFAULT_SETTINGS");
    let scripts = default.parent().unwrap().parent().unwrap();
    let styles =
        crate::session::load_era_styles(crate::fixtures::path("PARAMETERS").parent().unwrap())
            .unwrap();
    let names = std::array::from_fn(|_| Vec::new());

    let save = SaveFile::parse(&saved).unwrap();
    let [id, _, _, difficulty] = save.level_metadata().unwrap();
    let catalog = crate::campaign_store::load_catalog(&image, scripts).unwrap();
    let level = catalog.levels.get(catalog.find(id).unwrap()).unwrap();
    let scenario = crate::campaign_store::original_path(
        scripts,
        std::str::from_utf8(level.directory()).unwrap(),
    )
    .unwrap()
    .unwrap();
    let scenario = scenario.strip_prefix(scripts).unwrap().to_str().unwrap();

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
        transport_models: crate::traffic::models::Models::from_original(&image, &index, &archive)
            .unwrap(),
        road_routes: read("ROAD_ROUTE_TABLE"),
        scripts,
        parameters: &parameters,
        era_styles: styles.clone(),
        timetable: &timetable,
        scenario,
        difficulty: difficulty as i32,
        selected_character: 0,
        profile_name: b"Profile table",
        character_names: &names,
    };
    let policy = || Policy {
        seed: 0,
        auxiliary_prior_bytes: [0; 0x11c],
    };
    let assets = CommandAssets {
        image: &image,
        board: &board,
        file: &file,
    };
    let load = |bytes: &[u8]| {
        let mut session = Session::load_original(inputs(), policy(), bytes).unwrap();
        let save = SaveFile::parse(bytes).unwrap();
        session
            .restore_v2_extension_with_image(
                &save,
                assets.image,
                crate::compatibility::Mode::Modern,
            )
            .unwrap();
        session
    };

    let mut session = load(&saved);
    assert_eq!(session.roster.profiles.len(), 10);
    let mut differences = Vec::new();
    for (character, (engine, original)) in session
        .roster
        .profiles
        .iter()
        .zip(native.as_chunks::<PROFILE>().0)
        .enumerate()
    {
        // The first word links the live player: a heap pointer natively and a
        // reference here, so only its presence can be compared.
        assert_eq!(
            engine[..4] == [0; 4],
            original[..4] == [0; 4],
            "profile {character} player link"
        );
        differences.extend(
            (4..PROFILE)
                .filter(|at| !UNMODELLED_TRAITS.contains(at))
                .filter(|&at| engine[at] != original[at])
                .map(|at| (character, at)),
        );
    }
    assert!(
        differences.is_empty(),
        "{} profile bytes differ; first (profile, offset): {:x?}",
        differences.len(),
        &differences[..differences.len().min(24)]
    );

    // A save the engine writes now brings the same table back.
    let camera = crate::flyby::CameraSample {
        eye: [100., 120., 100.],
        target: [0.; 3],
        up: [0., 1., 0.],
        vertical_fov: 0.7,
    };
    let cameras = crate::save_menu::cameras(None, camera).unwrap();
    let written = session.save_v2(&image, cameras, 1).unwrap();
    // The stored table, which a load during an auction copies back, comes
    // first in the extension's AI record, after its length.
    let stored = SaveFile::parse(&written).unwrap();
    let extension = crate::save::extension::Extension::parse(&stored)
        .unwrap()
        .unwrap();
    assert!(
        extension.required(6).unwrap()[4..][..10 * PROFILE]
            == *session.roster.profiles.as_flattened(),
        "the engine's save does not hold the profile table"
    );
    let reloaded = load(&written);
    assert!(
        reloaded.roster.profiles == session.roster.profiles,
        "reloading the engine's save changed the profile table"
    );
}

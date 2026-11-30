//! The shared session and GUI host must publish vacancy at final removal.
use super::*;

#[test]
#[ignore = "requires original scripts, models and saved city"]
fn removal_footprints_session_boundary() {
    exercise(false);
}

#[test]
#[ignore = "requires original scripts, models and saved city"]
fn removal_footprints_live_host_boundary() {
    exercise(true);
}

fn exercise(live_host: bool) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            use crate::fresh_city::{Inputs, Policy, load_era_styles};
            let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
            let executable = read("EXE");
            let archive = read("ARCHIVE_BIN");
            let directory = read("ARCHIVE_DIR");
            let built = read("BUILD_FILE");
            let parameters = read("PARAMETERS");
            let timetable = read("TIMETABLE");
            let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
            let board = openmt2001::board::Board::from_v14(&image).unwrap();
            let file = openmt2001::build_file::BuildFile::parse(&built).unwrap();
            let index =
                openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
            let exe = openmt2001::fixtures::path("EXE");
            let scripts = exe.parent().unwrap().join("scripts");
            let names = std::array::from_fn(|_| Vec::new());
            let inputs = Inputs {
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
                era_styles: load_era_styles(
                    openmt2001::fixtures::path("PARAMETERS").parent().unwrap(),
                )
                .unwrap(),
                timetable: std::str::from_utf8(&timetable).unwrap(),
                scenario: "SCENARIO3",
                difficulty: 1,
                selected_character: 4,
                profile_name: b"Removal footprints",
                character_names: &names,
            };
            let mut session = Session::load_original(
                inputs,
                Policy {
                    seed: 0x12345678,
                    auxiliary_prior_bytes: [0; 0x11c],
                },
                &read("SAVE_ONE"),
            )
            .unwrap();
            let assets = CommandAssets {
                image: &image,
                board: &board,
                file: &file,
            };

            fn word(bytes: &[u8], at: usize) -> u32 {
                u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
            }
            let (building, category, after) = session
                .world
                .buildings
                .iter()
                .enumerate()
                .find_map(|(i, b)| {
                    if b[0x3f] == 0 || word(b, 0x14) != 4 {
                        return None;
                    }
                    let category = word(b, 0x40).checked_sub(0x617628)? as usize / 380;
                    let mut cleared = *session.world.categories.get(category)?;
                    if b[6] >= 7 || b[7] >= 7 {
                        return None;
                    }
                    for x in b[4]..=b[6] {
                        for y in b[5]..=b[7] {
                            cleared[0x9c + usize::from(x) * 7 + usize::from(y)] = 0;
                        }
                    }
                    let after = openmt2001::ai_space::area_range(&cleared);
                    (after != session.world.category_footprints[category]
                        && session.world.category_footprints[category] != [0; 2])
                        .then_some((i, category, after))
                })
                .expect("save must contain a building whose removal changes vacancy");
            session.world.city.pending_world = Default::default();
            assert!(
                session
                    .world
                    .city
                    .pending_world
                    .demolish(category as u32, &mut session.world.city.buildings[building])
                    .unwrap()
            );
            session.world.pending_world.records[0][3] = 1;
            session.world.pending_world.records[0][4] = u32::MAX;
            let before = session.world.category_footprints;
            if live_host {
                session.world.pause = Default::default();
                let mut host = Host::new([0.; 3]);
                host.begin_presentation(&session).unwrap();
                host.set_running(true);
                host.policy.scheduler.iterations = 1;
                host.tick(&mut session, &assets);
                assert!(host.failure.is_none(), "{:?}", host.failure);
            } else {
                session
                    .advance_pending(
                        &image,
                        &board,
                        &mut openmt2001::pending_world::Controls {
                            network_enabled: false,
                            network_override: false,
                            effect_model_reference: 0,
                        },
                        |_, _| Ok(0),
                    )
                    .unwrap();
            }
            assert_eq!(
                session.world.pending_world.count, 0,
                "removal must actually execute"
            );
            assert_eq!(session.world.buildings[building][0x3f], 0);
            assert_ne!(before[category], after);
            assert_eq!(session.world.category_footprints[category], after);
            let mut expected = [[0; 2]; 52];
            openmt2001::ai_space::refresh_all(&mut expected, &session.world.categories, &image)
                .unwrap();
            assert_eq!(session.world.category_footprints, expected);
        })
        .unwrap()
        .join()
        .unwrap();
}

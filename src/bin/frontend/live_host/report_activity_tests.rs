//! Original-backed integration through Host::frame, without a window/event loop.
use super::*;

#[test]
fn report_timer_without_open_panel_does_not_require_media_probe() {
    let (process, _) = process_runtime::test_frontend_startup();
    let mut host = Host::new([0.; 3]);
    host.process_runtime = Some(process.clone());
    assert_eq!(
        process.byte(process_runtime::Byte::Media8fca98),
        Err(process_runtime::Error::MediaProbeUnavailable)
    );
    assert!(host.report_media_blocked().unwrap());

    let (subscription, _stream) = openmt2001::business_report::activity::subscribe(0, 0);
    host.report_activity = Some(subscription);
    assert!(host.report_media_blocked().is_err());
    process
        .validate_media(process_runtime::MediaSite::Startup4b94eb, || {
            Ok(process_runtime::MediaOutcome::Valid)
        })
        .unwrap();
    assert!(!host.report_media_blocked().unwrap());
}

#[test]
#[ignore = "requires original scripts, models and saved city"]
fn report_activity_live_host_refreshes_and_closes_on_registered_tick() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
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
                profile_name: b"Report activity",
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
            for class in [0u32, 1] {
                let business = session
                    .world
                    .ledgers
                    .businesses
                    .iter()
                    .position(|r| {
                        r[0x21c] != 0 && u32::from_le_bytes(r[..4].try_into().unwrap()) == class
                    })
                    .unwrap();
                let record = session.world.ledgers.businesses[business];
                let building = usize::from(u16::from_le_bytes(record[8..10].try_into().unwrap()));
                let original_building = session.world.buildings[building];
                for disappearance in [false, true] {
                    session.world.ledgers.businesses[business] = record;
                    session.world.buildings[building] = original_building;
                    for task in &mut session.hooks.timers {
                        task[0] = u8::from(
                            u32::from_le_bytes(task[16..20].try_into().unwrap()) == 0x4baa10,
                        );
                        task[12..16].fill(0);
                    }
                    let mut host = Host::new([0.; 3]); // local pause must still admit activity
                    let (subscription, stream) =
                        openmt2001::business_report::activity::subscribe(building, class);
                    host.report_activity = Some(subscription);
                    // Observable figures and owner can change while the panel is open.
                    session.world.ledgers.businesses[business][0x80] = 37;
                    session.world.ledgers.businesses[business][10] = 0;
                    host.frame(&mut session, &assets, 1999);
                    assert!(host.failure.is_none(), "{:?}", host.failure);
                    assert!(stream.updates.try_recv().is_err());
                    host.frame(&mut session, &assets, 1);
                    let sample = stream.updates.try_recv().unwrap().unwrap().unwrap();
                    assert_eq!(sample.record[0x80], 37);
                    assert_eq!(sample.record[10], 0);
                    if disappearance {
                        session.world.buildings[building][0x1c..0x20]
                            .copy_from_slice(&u32::MAX.to_le_bytes());
                    } else {
                        session.world.ledgers.businesses[business][..4]
                            .copy_from_slice(&(1 - class).to_le_bytes());
                    }
                    host.frame(&mut session, &assets, 1999);
                    assert!(stream.updates.try_recv().is_err());
                    host.frame(&mut session, &assets, 1);
                    assert!(host.failure.is_none(), "{:?}", host.failure);
                    assert!(stream.updates.try_recv().unwrap().unwrap().is_none());
                    assert!(host.report_activity.is_none());
                }
                session.world.ledgers.businesses[business] = record;
                session.world.buildings[building] = original_building;
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

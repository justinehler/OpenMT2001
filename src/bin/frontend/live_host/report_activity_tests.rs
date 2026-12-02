//! Report activity through the real host tick, without a window/event loop.
use super::*;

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
                    host.game_active = true;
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

#[test]
fn awaiting_media_probe_does_not_block_two_second_report_activity() {
    use openmt2001::business_report::activity;
    let mut host = Host::new([0.; 3]);
    let process = process_runtime::test_fixture();
    assert_eq!(
        process.byte(process_runtime::Byte::Media8fca98),
        Err(process_runtime::Error::MediaProbeUnavailable)
    );
    host.process_runtime = Some(process.clone());
    let (subscription, stream) = activity::subscribe(0, 0);
    host.report_activity = Some(subscription);
    let mut tasks = openmt2001::timers::startup_tasks([0; 20])
        .into_iter()
        .filter(|task| u32::from_le_bytes(task[16..20].try_into().unwrap()) == 0x4baa10)
        .collect();
    let mut samples = 0;
    for _ in 0..5 {
        for elapsed in [1999, 1] {
            let result = openmt2001::timers::dispatch(&mut tasks, elapsed, |_, address, _| {
                assert_eq!(address, 0x4baa10);
                let closed = host.tick_report_activity(|_| {
                    samples += 1;
                    Ok(Some(activity::Sample {
                        business: 0,
                        record: [0; 544],
                        catalog: openmt2001::business_pool::BusinessCatalog::from_rows(
                            [[0; 116]; 45],
                        ),
                        commodities: [[0; 28]; 32],
                        products: vec![],
                        capacity: 0,
                    }))
                })?;
                assert!(!closed);
                Ok(())
            });
            assert!(result.is_ok(), "activity tick failed: {result:?}");
            assert!(host.report_activity.is_some());
            if elapsed == 1999 {
                assert!(stream.updates.try_recv().is_err());
            } else {
                assert!(stream.updates.try_recv().unwrap().unwrap().is_some());
            }
        }
    }
    assert_eq!(
        samples, 5,
        "all five report ticks must sample across ten seconds"
    );
    assert!(host.failure.is_none());
    assert_eq!(
        process.byte(process_runtime::Byte::Media8fca98),
        Err(process_runtime::Error::MediaProbeUnavailable)
    );
}

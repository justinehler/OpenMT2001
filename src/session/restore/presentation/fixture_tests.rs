//! Production Session loading through the presentation boundary. These tests
//! need supplied assets, but never start either game or a renderer.
use super::*;
use crate::session::{Inputs, Policy, Session};
use std::{fs, thread, time::Duration};

fn load(mode: u32, port: Option<&Port>) -> Vec<u8> {
    load_with_early_queue(mode, port, false)
}

fn load_with_early_queue(mode: u32, port: Option<&Port>, early_queue: bool) -> Vec<u8> {
    let read = |key| fs::read(crate::fixtures::path(key)).unwrap();
    let executable = read("EXE");
    let image = crate::pe::PeImage::parse(&executable).unwrap();
    let board = crate::board::Board::from_v14(&image).unwrap();
    let build = read("BUILD_FILE");
    let file = crate::build_file::BuildFile::parse(&build).unwrap();
    let archive = read("ARCHIVE_BIN");
    let directory = read("ARCHIVE_DIR");
    let index = crate::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameters = read("PARAMETERS");
    let timetable = read("TIMETABLE");
    let default = crate::fixtures::path("DEFAULT_SETTINGS");
    let scripts = default.parent().unwrap().parent().unwrap();
    let mut bytes = read("SAVE_ONE");
    if early_queue {
        // Main admits kind > 1 queue nodes and removes them without a world
        // callback. Such a record must not narrow detached load admission just
        // because a later camera or timing record needs a joined UI elsewhere.
        let save = crate::save::SaveFile::parse(&bytes).unwrap();
        let at = save
            .sections
            .iter()
            .find(|s| s.tag == 0x100)
            .unwrap()
            .offset;
        let mut queue = Vec::new();
        for word in [0x4000u32, 24, 2, 0, 0, 0, 0, 0] {
            queue.extend_from_slice(&word.to_le_bytes());
        }
        bytes.splice(at..at, queue);
    }
    let save = crate::save::SaveFile::parse(&bytes).unwrap();
    let original_clock = save.clock().unwrap();
    assert_eq!(original_clock.timing[4], 0, "fixture must be normal mode");
    let timing = save
        .sections
        .iter()
        .find(|section| section.tag == 0x400)
        .unwrap()
        .offset
        + 8;
    let cameras = save.cameras().unwrap().map(|record| *record);
    bytes[timing + 16..timing + 20].copy_from_slice(&mode.to_le_bytes());
    let names = std::array::from_fn(|_| Vec::new());
    let mut session = Session::load_original_joined_with_port(
        Inputs {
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
            scripts,
            parameters: std::str::from_utf8(&parameters).unwrap(),
            era_styles: crate::session::load_era_styles(
                crate::fixtures::path("PARAMETERS").parent().unwrap(),
            )
            .unwrap(),
            timetable: std::str::from_utf8(&timetable).unwrap(),
            scenario: "SCENARIO3",
            difficulty: 1,
            selected_character: 4,
            profile_name: b"Saved session",
            character_names: &names,
        },
        Policy {
            seed: 0x12345678,
            auxiliary_prior_bytes: [0; 0x11c],
        },
        &bytes,
        None,
        None,
        None,
        None,
        None,
        None,
        port,
    )
    .unwrap();
    let mut expected_clock = original_clock;
    expected_clock.timing[4] = mode;
    assert_eq!(session.world.clock, expected_clock);
    assert_eq!(session.saved_cameras, Some(cameras));
    session
        .save_v2(&image, cameras, original_clock.timing[5])
        .unwrap()
}

#[test]
#[ignore = "requires supplied original city assets and SAVE_ONE"]
fn detached_load_retains_admission_of_presentation_after_inert_queue() {
    thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            assert_eq!(load(0, None), load_with_early_queue(0, None, true));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
#[ignore = "requires supplied original city assets and SAVE_ONE"]
fn production_load_sends_camera_and_saved_mode_before_returning() {
    let mut normal_port_save = None;
    for mode in [0, 3] {
        let (port, inbox) = channel();
        let worker = thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(move || load(mode, Some(&port)))
            .unwrap();
        let mut commands = Vec::new();
        loop {
            match inbox.0.recv_timeout(Duration::from_secs(60)) {
                Ok(request) => {
                    commands.push(request.command.clone());
                    request.complete(Ok(()));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(error) => panic!("load presentation stalled: {error}"),
            }
        }
        let saved = worker.join().unwrap();
        assert!(matches!(commands.as_slice(), [
            Command::InterfaceMode(0),
            Command::Camera { index: 0, .. },
            Command::Camera { index: 1, .. },
            Command::InterfaceMode(saved_mode),
        ] if *saved_mode == mode as i32));
        if mode == 0 {
            normal_port_save = Some(saved);
        }
    }
    let detached = thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| load(0, None))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(
        normal_port_save.unwrap(),
        detached,
        "port must not change the normal-mode simulation state"
    );
}

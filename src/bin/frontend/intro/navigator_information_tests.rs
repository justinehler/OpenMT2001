//! Supplied tutorial VM and real minimap selection service, without a window/GPU.
use super::*;
use crate::tutorial_two_interaction::Pick;

#[test]
#[ignore = "requires supplied tutorial scripts, city and panel assets; CPU"]
fn original_tutorial_one_navigator_information() {
    run(100000);
}
#[test]
#[ignore = "requires supplied tutorial scripts, city and panel assets; CPU"]
fn original_tutorial_two_navigator_information() {
    run(100001);
}
#[test]
#[ignore = "requires supplied tutorial scripts, city and panel assets; CPU"]
fn original_tutorial_eleven_navigator_information() {
    run(100010);
}
#[test]
#[ignore = "requires supplied tutorial scripts, city and panel assets; CPU"]
fn original_tutorial_twelve_navigator_information() {
    run(100011);
}

fn run(id: u32) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || body(id))
        .unwrap()
        .join()
        .unwrap();
}
fn body(id: u32) {
    use crate::intro::camera_producer_live_tests::{inputs, setup};
    let _warnings = openmt2001::lua4::deny_warnings();
    let scratch = openmt2001::fixtures::ScratchDirectory::new("NAVIGATOR_INFORMATION");
    let inputs = inputs(scratch.0.join("profiles"));
    let image = openmt2001::pe::PeImage::parse(&inputs.executable).unwrap();
    let board = inputs.styled_board(&image).unwrap();
    let file = openmt2001::build_file::BuildFile::parse(&inputs.build_file).unwrap();
    let assets = crate::fresh_city::CommandAssets {
        image: &image,
        board: &board,
        file: &file,
    };
    let index =
        openmt2001::archive::ArchiveIndex::parse(&inputs.directory, inputs.archive.len() as u64)
            .unwrap();
    let selection = crate::selection::Assets::load(&image, &index, &inputs.archive).unwrap();
    let navigation =
        crate::navigation::Navigation::load(&index, &inputs.archive, &inputs.executable).unwrap();
    let mut launch = setup(&inputs);
    launch.preview = crate::singleplayer::Preview::Scenario(id);
    let (loaded, mut session) = inputs
        .fresh_preview(launch, fresh_city_camera().0, &mut SnapshotCache::default())
        .unwrap();
    let controls = camera_producer::Controls {
        camera: fresh_city_camera().0,
        controls: fresh_city_camera().1,
        inertia: openmt2001::camera::BlockCameraInertia::new(
            fresh_city_camera().0.eye,
            fresh_city_camera().0.target,
        ),
        saved: false,
        building: false,
        building_angle: 0.,
        selected: None,
    };
    let initial = camera_producer::Initial::from_loaded(&loaded, controls).unwrap();
    let (publisher, _reader) =
        crate::save_menu::camera_source::channel(session.world.topology.epoch());
    let mut parked = Some(camera_producer::new_process_owner().unwrap());
    let mut view = Inspection::camera_refresh_test_fixture(&inputs, loaded.scene, &navigation);
    view.block_information = loaded.block_information;
    view.camera_producer =
        Some(camera_producer::Producer::attach(&mut parked, publisher, &initial).unwrap());
    initial.active.put(&mut view);
    let mut host = crate::live_host::Host::new(view.camera.eye);
    host.begin_presentation(&session).unwrap();
    host.set_running(true);
    host.frame(&mut session, &assets, 20);
    let dismiss =
        |host: &mut crate::live_host::Host, session: &mut crate::fresh_city::Session<'_>, n| {
            let prompts = host.status(session).prompt_state;
            let reply = {
                let mut prompts = prompts.lock();
                assert_eq!(prompts.request().unwrap().dismissal_id, n);
                prompts.dialog_button(0);
                prompts.take_dialog_replies().pop().unwrap()
            };
            host.human_dialog_reply(session, &assets, reply).unwrap();
        };
    let target = |status: &crate::live_host::Status| {
        selection
            .blocks
            .iter()
            .find(|block| {
                status.tutorial_interaction.callback(Pick::BlockEntry {
                    category_id: block.id as u32,
                }) == Some(1)
            })
            .unwrap()
            .id as u32
    };
    if id == 100000 {
        for n in 2..=5 {
            dismiss(&mut host, &mut session, n);
        }
    } else {
        dismiss(&mut host, &mut session, 2);
        if id == 100001 {
            dismiss(&mut host, &mut session, 3);
            dismiss(&mut host, &mut session, 4);
            host.tutorial_event(&mut session, &assets, 73).unwrap();
        }
        let category_id = target(&host.status(&session));
        assert!(
            host.tutorial_pick(&mut session, &assets, Pick::BlockEntry { category_id })
                .unwrap()
        );
        if id == 100001 {
            dismiss(&mut host, &mut session, 7);
            let slot = view
                .scene
                .inspection_buildings
                .iter()
                .find(|b| b.category as u32 == category_id)
                .unwrap()
                .runtime_slot
                .unwrap();
            assert!(
                host.tutorial_pick(&mut session, &assets, Pick::Building { slot })
                    .unwrap()
            );
            for n in 9..=11 {
                dismiss(&mut host, &mut session, n);
            }
        } else {
            dismiss(&mut host, &mut session, 4);
            let control = host
                .status(&session)
                .tutorial_enabled_controls
                .into_iter()
                .find(|&id| id != 103)
                .unwrap();
            host.tutorial_event(&mut session, &assets, control).unwrap();
            for n in if id == 100010 { 6..=6 } else { 6..=9 } {
                dismiss(&mut host, &mut session, n);
            }
        }
    }
    let status = host.status(&session);
    assert!(status.failure.is_none(), "{:?}", status.failure);
    assert!(status.tutorial_enabled_controls.contains(&103));
    let category_id = if id == 100000 {
        selection.blocks[0].id as u32
    } else {
        target(&status)
    };
    let category = selection
        .blocks
        .iter()
        .position(|b| b.id as u32 == category_id)
        .unwrap();
    view.live_status = Some(status);
    // Include a previously packed body: selection must reopen the original panel.
    view.details_visible = false;
    view.operations.select(Some(0));
    host.tutorial_event(&mut session, &assets, 103).unwrap();
    let status = host.status(&session);
    view.apply_navigator_input(
        category_id,
        status.tutorial_controls,
        status.tutorial_enabled_controls.clone(),
        &selection,
    )
    .unwrap();
    assert_eq!(
        view.selected,
        Some(crate::selection::Hit {
            category,
            building: None
        })
    );
    assert!(matches!(
        information_target(view.selected, &view.scene.inspection_buildings),
        InformationTarget::Block(_)
    ));
    assert!(
        view.block_information
            .as_ref()
            .unwrap()
            .available(category_id as usize)
    );
    assert!(view.operations.building.is_none());
    assert!(!view.strategic);
    assert!(view.main_panel_visible());
    assert!(
        view.details_visible,
        "tutorial {id}: minimap selection must show the populated information body"
    );
    assert!(
        view.title_state.is_none(),
        "selection must rebuild the report"
    );
    // Each original event advances one stage. The shipped utility/railroad
    // lessons leave the Navigator enabled between adjacent stages; a held
    // pointer therefore advances again on the next native input pass.
    assert_eq!(
        status.prompt_state.request().unwrap().dismissal_id,
        match id {
            100000 => 7,
            100001 => 13,
            100010 => 8,
            100011 => 11,
            _ => unreachable!(),
        }
    );
    if id == 100010 {
        dismiss(&mut host, &mut session, 8);
        for expected in [10, 11] {
            assert!(
                host.status(&session)
                    .tutorial_enabled_controls
                    .contains(&103)
            );
            host.tutorial_event(&mut session, &assets, 103).unwrap();
            assert_eq!(
                host.status(&session)
                    .prompt_state
                    .request()
                    .unwrap()
                    .dismissal_id,
                expected
            );
        }
    } else if id == 100011 {
        for expected in [12, 13] {
            assert!(
                host.status(&session)
                    .tutorial_enabled_controls
                    .contains(&103)
            );
            host.tutorial_event(&mut session, &assets, 103).unwrap();
            assert_eq!(
                host.status(&session)
                    .prompt_state
                    .request()
                    .unwrap()
                    .dismissal_id,
                expected
            );
        }
    }
    let _ = view.camera_producer.take().unwrap().retire();
}

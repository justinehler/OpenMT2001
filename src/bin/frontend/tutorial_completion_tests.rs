//! Independent coverage for lessons previously hidden behind Tutorial6's flow.
use crate::fresh_city::{Inputs, Policy, Session};
use std::fs;

#[test]
#[ignore = "requires shipped Tutorial6A scripts and original assets"]
fn original_tutorial_six_a_completion_flow() {
    short_tutorial(100006);
}

#[test]
#[ignore = "requires shipped Tutorial7 scripts and original assets"]
fn original_tutorial_seven_completion_flow() {
    short_tutorial(100007);
}

fn short_tutorial(id: u32) {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(move || short_tutorial_body(id))
        .unwrap()
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
}

fn short_tutorial_body(id: u32) {
    let _warnings = openmt2001::lua4::deny_warnings();
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let executable = read("OPENMT2001_EXE");
    let archive = read("OPENMT2001_ARCHIVE_BIN");
    let directory = read("OPENMT2001_ARCHIVE_DIR");
    let build = read("OPENMT2001_BUILD_FILE");
    let parameters = read("OPENMT2001_PARAMETERS");
    let timetable = read("OPENMT2001_TIMETABLE");
    let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
    let board = openmt2001::board::Board::from_v14(&image).unwrap();
    let file = openmt2001::build_file::BuildFile::parse(&build).unwrap();
    let index = openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let exe = openmt2001::fixtures::path("EXE");
    let scripts = exe.parent().unwrap().join("scripts");
    let language = exe
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("US/language/usa");
    let names = crate::fresh_city::character_names(&image, &language).unwrap();
    let parameter_path = openmt2001::fixtures::path("PARAMETERS");
    let era_styles = crate::fresh_city::load_era_styles(parameter_path.parent().unwrap()).unwrap();
    let installer = parameter_path.parent().unwrap().parent().unwrap();
    let offsets = fs::read(language.join("tycoon.off")).unwrap();
    let text = fs::read(language.join("tycoon.bin")).unwrap();
    let mut at = 0;
    let strings = offsets
        .as_chunks::<2>()
        .0
        .iter()
        .map(|length| {
            let end = at + usize::from(u16::from_le_bytes(*length));
            let value = &text[at..end];
            at = end;
            value
        })
        .collect::<Vec<_>>();
    assert_eq!(at, text.len());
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
            road_routes: read("OPENMT2001_ROAD_ROUTE_TABLE"),
            scripts: &scripts,
            parameters: std::str::from_utf8(&parameters).unwrap(),
            era_styles,
            timetable: std::str::from_utf8(&timetable).unwrap(),
            scenario: crate::scenarios::find(id).unwrap().token,
            difficulty: 0,
            selected_character: 0,
            profile_name: b"Tutorial completion",
            character_names: &names,
        },
        Policy {
            seed: 0x12345678,
            auxiliary_prior_bytes: [0; 0x11c],
        },
    )
    .unwrap();
    // Direct lesson admission does not claim earlier menu/profile progression.
    let profile = openmt2001::fixtures::scratch("ECONOMY").join(format!(
        "tutorial{id}-standalone-{}-{}.profile",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    crate::campaign_store::save_progress(&session.catalog, &profile).unwrap();
    session.campaign_profile = Some(profile.clone());
    let assets = crate::fresh_city::CommandAssets {
        image: &image,
        board: &board,
        file: &file,
    };
    let prompt_assets =
        crate::prompt::Assets::load(&index, &archive, installer, &strings, &image).unwrap();
    let mut host = crate::live_host::Host::new([0., 20., 0.]);
    host.enable_direct_end_presentation();
    host.begin_presentation(&session).unwrap();
    host.set_running(true);
    host.frame(&mut session, &assets, 20);
    let status = host.status(&session);
    assert!(
        status.failure.is_none(),
        "Tutorial{id}: {:?}",
        status.failure
    );
    assert!(!status.tutorial_completed);
    let mut modal = crate::prompt::State::default();
    modal.apply_requests(status.prompts, &status.prompt_closes);
    let acknowledge = |session: &mut Session<'_>,
                       host: &mut crate::live_host::Host,
                       modal: &mut crate::prompt::State,
                       expected| {
        assert_eq!(modal.request().map(|p| p.dismissal_id), Some(expected));
        let status = host.status(session);
        assert!(
            status.failure.is_none(),
            "Tutorial{id}: {:?}",
            status.failure
        );
        let bounds = prompt_assets.button_at(status.tutorial_interaction.prompt_offset());
        modal.cursor([(bounds[0] + bounds[2]) * 0.5, (bounds[1] + bounds[3]) * 0.5]);
        assert_eq!(modal.left_button(true, bounds), None);
        assert_eq!(
            modal.left_button_with(false, bounds, |presenter, dismissal| {
                session
                    .dispatch_session_event(
                        "InterfacePromptDismiss",
                        i32::try_from(dismissal).unwrap(),
                        &assets,
                        false,
                    )
                    .unwrap();
                let status = host.status(session);
                assert!(
                    status.failure.is_none(),
                    "Tutorial{id}: {:?}",
                    status.failure
                );
                presenter.apply_requests(status.prompts, &status.prompt_closes);
            }),
            Some(expected)
        );
    };
    for dismissal in 2..=if id == 100006 { 3 } else { 7 } {
        acknowledge(&mut session, &mut host, &mut modal, dismissal);
        if id == 100007 && dismissal == 2 {
            assert!(host.status(&session).event_list_visible);
            host.frame(&mut session, &assets, 20);
            assert!(host.status(&session).event_list_settled);
        }
    }
    if id == 100007 {
        let comparison_assets =
            crate::comparison::Assets::load(&index, &archive, installer, &strings, &executable)
                .unwrap();
        let players = crate::player_info::State::from_runtime(
            &session.roster.manager,
            &session.world.ledgers.players,
            session.roster.status.current_player,
        )
        .unwrap();
        let data = crate::comparison::Data::from_runtime(
            &session.world,
            &players.records,
            &image,
            0x591318,
        )
        .unwrap();
        let mut comparison = crate::comparison::View::new(data);
        let right = (0..960)
            .flat_map(|y| (0..1280).map(move |x| [x, y]))
            .find(|&point| comparison_assets.button_at(&comparison.state, point) == Some(2))
            .unwrap();
        assert_eq!(modal.request().map(|p| p.dismissal_id), Some(8));
        let prompt_before_cancel = session.scripts.runtime.number("g_currentprompt").unwrap();
        comparison.pointer(&comparison_assets, Some(right));
        assert_eq!(comparison.mouse(true), None);
        comparison.pointer(&comparison_assets, None);
        assert_eq!(comparison.mouse(false), None);
        assert_eq!(comparison.state.mode, 0);
        assert_eq!(
            session.scripts.runtime.number("g_currentprompt").unwrap(),
            prompt_before_cancel
        );
        for mode in [1, 3, 4, 5] {
            assert!(
                host.status(&session)
                    .tutorial_enabled_controls
                    .contains(&78)
            );
            comparison.pointer(&comparison_assets, Some(right));
            assert_eq!(comparison.mouse(true), None);
            assert_eq!(comparison.mouse(false), Some(2));
            host.tutorial_event(&mut session, &assets, 78).unwrap();
            assert_eq!(comparison.state.mode, mode);
        }
        let status = host.status(&session);
        assert!(status.failure.is_none(), "Tutorial7: {:?}", status.failure);
        assert!(!status.tutorial_enabled_controls.contains(&78));
        modal.apply_requests(status.prompts, &status.prompt_closes);
        for dismissal in 9..=16 {
            acknowledge(&mut session, &mut host, &mut modal, dismissal);
        }
    }
    host.frame(&mut session, &assets, 20);
    use crate::live_host::camera_bridge::EndPresentation as Ui;
    for expected in [
        Ui::StopFireworks,
        Ui::HideScenes,
        Ui::ResetTransport,
        Ui::Mode0,
        Ui::Mode4,
        Ui::Frontend,
    ] {
        let mut status = host.status(&session);
        assert!(
            status.failure.is_none(),
            "Tutorial{id} End: {:?}",
            status.failure
        );
        assert!(status.direct_end_pending && !status.tutorial_completed);
        assert_eq!(status.end_presentation.len(), 1);
        let effect = status.end_presentation.pop().unwrap();
        assert_eq!(effect.step(), &expected);
        if expected == Ui::Frontend {
            host.focus(
                &mut session.world.pause,
                &mut session.hooks.timers,
                false,
                |_| Ok(openmt2001::native_input::focus::Prefix::Complete(None)),
            )
            .unwrap();
            let pending_profile = fs::read(&profile).unwrap();
            // Minimized/unfocused windows may receive no UI draw service at
            // all. Even very large worker time deltas cannot retire this owner.
            for _ in 0..128 {
                host.frame(&mut session, &assets, i32::MAX);
                let waiting = host.status(&session);
                assert!(
                    waiting.failure.is_none(),
                    "Tutorial{id}: {:?}",
                    waiting.failure
                );
                assert!(waiting.direct_end_pending && !waiting.tutorial_completed);
            }
            assert_eq!(fs::read(&profile).unwrap(), pending_profile);
            host.focus(
                &mut session.world.pause,
                &mut session.hooks.timers,
                true,
                |_| Ok(openmt2001::native_input::focus::Prefix::Complete(None)),
            )
            .unwrap();
            // Slow decoding remains pending even when the UI is being serviced.
            for _ in 0..128 {
                assert!(!effect.apply(|_, _| Ok(false)).unwrap());
                host.frame(&mut session, &assets, 20);
                let waiting = host.status(&session);
                assert!(
                    waiting.failure.is_none(),
                    "Tutorial{id}: {:?}",
                    waiting.failure
                );
                assert!(waiting.direct_end_pending && !waiting.tutorial_completed);
            }
        }
        // This CPU boundary test acknowledges delivery, not real UI rendering
        // or music attachment. The actual shipped script drives End above.
        assert!(effect.apply(|_, _| Ok(true)).unwrap());
        host.frame(&mut session, &assets, 20);
    }
    let status = host.status(&session);
    assert!(
        status.failure.is_none(),
        "Tutorial{id} End: {:?}",
        status.failure
    );
    assert!(
        status.tutorial_completed,
        "Tutorial{id} must reach its shipped direct End"
    );
    let recorded = fs::read(&profile).unwrap();
    host.frame(&mut session, &assets, 40);
    assert_eq!(fs::read(&profile).unwrap(), recorded);
    let mut catalog = crate::campaign_store::load_catalog(&image, &scripts).unwrap();
    crate::campaign_store::load_progress(&mut catalog, &profile).unwrap();
    for tutorial in crate::scenarios::TUTORIALS {
        let completed = catalog
            .levels
            .iter()
            .find(|level| level.id() == tutorial.id)
            .unwrap()
            .completed();
        assert_eq!(
            completed,
            [tutorial.id == id, false, false],
            "{} completion",
            tutorial.token
        );
    }
    fs::remove_file(profile).unwrap();
}

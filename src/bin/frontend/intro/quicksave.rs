//! Guard logic and live-city dispatch for instant Quick-Save (`F5`) and
//! Quick-Load (`F9`).
//!
//! Kept modular so every modal, text-input, tutorial, multiplayer, and
//! round-trip file boundary is directly tested without requiring a GPU window.
use super::*;
use openmt2001::stall::SenderExt;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Save,
    Load,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct GuardContext {
    pub has_live_session: bool,
    pub text_focused: bool,
    pub chat_open: bool,
    pub save_visible: bool,
    pub options_or_settings_visible: bool,
    pub prompt_blocking: bool,
    pub auction_visible: bool,
    pub result_or_stats_active: bool,
    pub tutorial_controls_disabled: bool,
    pub tutorial_session: bool,
    pub multiplayer: bool,
    pub busy: bool,
    pub session_failed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Allow,
    Ignore,
    Notice {
        headline: &'static str,
        detail: &'static str,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    None,
    StartQuickLoad {
        path: PathBuf,
        profile_root: PathBuf,
    },
}

pub(super) fn evaluate(action: Action, ctx: &GuardContext) -> Decision {
    if !ctx.has_live_session
        || ctx.text_focused
        || ctx.chat_open
        || ctx.save_visible
        || ctx.options_or_settings_visible
        || ctx.prompt_blocking
        || ctx.auction_visible
        || ctx.result_or_stats_active
        || ctx.tutorial_controls_disabled
        || ctx.busy
    {
        return Decision::Ignore;
    }
    if ctx.multiplayer {
        return match action {
            Action::Load => Decision::Notice {
                headline: "Quick-load disabled in multiplayer",
                detail: "Quick-save and quick-load are single-player only.",
            },
            Action::Save => Decision::Notice {
                headline: "Quick-save disabled in multiplayer",
                detail: "Manual saves are disabled in multiplayer games.",
            },
        };
    }
    if action == Action::Save {
        if ctx.tutorial_session {
            return Decision::Notice {
                headline: "Quick-save disabled in tutorials",
                detail: "Manual saves are disabled during tutorials.",
            };
        }
        if ctx.session_failed {
            return Decision::Ignore;
        }
    }
    Decision::Allow
}

pub(super) fn guard_context(
    inspection: Option<&Inspection>,
    loading: bool,
    pending_load: bool,
) -> GuardContext {
    let Some(view) = inspection else {
        return GuardContext::default();
    };
    let status = view.live_status.as_ref();
    GuardContext {
        has_live_session: view._fresh_session.is_some(),
        text_focused: view.text_focused(),
        chat_open: view.chat_panel.open,
        save_visible: view.save_visible(),
        options_or_settings_visible: view.options_visible()
            || view.settings_visible()
            || view.game_options.quit_prompt.request().is_some(),
        prompt_blocking: view.prompts.blocks_controls(),
        auction_visible: view.auction_visible(),
        result_or_stats_active: view.result.is_some()
            || view.result_pending.is_some()
            || view.stats_requested
            || status.is_some_and(|s| {
                s.result_request.is_some()
                    || s.result_review.is_some()
                    || s.result_notice
                    || s.stats.is_some()
            }),
        tutorial_controls_disabled: status.is_some_and(|s| s.tutorial_controls.all_disabled),
        tutorial_session: status.is_some_and(|s| s.tutorial_session),
        multiplayer: view.connected || status.is_some_and(|s| s.network_enabled),
        busy: loading
            || pending_load
            || view.quicksave_pending.is_some()
            || view.save_pending.is_some()
            || view.camera_capture_pending.is_some(),
        session_failed: status.is_some_and(|s| s.failure.is_some())
            || view
                .camera_producer
                .as_ref()
                .is_some_and(|p| p.error().is_some()),
    }
}

/// Whether the bytes of a quick-save are a save this game can restore: the
/// checks every load makes before it takes a world (`refusal::validate_save`,
/// the original's session option word, the interim load-mode rule), without
/// a level catalog or a city. `compatibility` is the executable's record.
pub(super) fn check_restorable(
    bytes: &[u8],
    compatibility: &[u8],
    release: openmt2001::executable::release::Release,
) -> Result<(), crate::load::Failure> {
    let (save, _) = crate::load::refusal::validate_save(bytes, compatibility)?;
    crate::load::refusal::check_session_options(&save, release)?;
    super::interim_load_mode::validate_save(&save)
}

/// The banner line when a quick-save was refused before anything
/// was given up: what is wrong with it, and that the game is as it was.
fn refusal_detail(failure: &crate::load::Failure) -> String {
    use crate::load::Failure;
    let what = match failure {
        Failure::Incompatible => "quicksave.sav is from another game version".to_owned(),
        Failure::Damaged(_) => "quicksave.sav is damaged or incomplete".to_owned(),
        Failure::Unreadable(detail) => format!(
            "quicksave.sav could not be read because {}",
            openmt2001::user_files::why(detail)
        ),
        Failure::UnavailableLevel(_) => "quicksave.sav is for a level not in this game".to_owned(),
        Failure::UnsupportedAuction => {
            "quicksave.sav was saved in an auction by the original game".to_owned()
        }
        Failure::Storage(detail) => crate::load::refusal::problem_line(detail)
            .trim_end_matches('.')
            .to_owned(),
    };
    format!("{what}. Your game is untouched.")
}

/// `preflight` reads and checks the quick-save at `path` before the live
/// city is given up (see `check_restorable`).
#[allow(clippy::too_many_arguments)]
pub(super) fn dispatch(
    action: Action,
    inspection: &mut Option<Inspection>,
    menu_profile_root: Option<PathBuf>,
    loading: bool,
    pending_load: bool,
    banner: &mut crate::autosave_notice::QuickSaveBanner,
    now: Instant,
    preflight: &dyn Fn(&Path) -> Result<(), crate::load::Failure>,
) -> Outcome {
    let ctx = guard_context(inspection.as_ref(), loading, pending_load);
    match evaluate(action, &ctx) {
        Decision::Ignore => Outcome::None,
        Decision::Notice { headline, detail } => {
            banner.show(headline, detail, now);
            Outcome::None
        }
        Decision::Allow => match action {
            Action::Save => {
                let Some(view) = inspection.as_mut() else {
                    return Outcome::None;
                };
                view.commit_camera();
                let Some(sender) = &view._fresh_session else {
                    return Outcome::None;
                };
                let (reply, result) = mpsc::channel();
                let request = FreshRequest::QuickSave {
                    camera: view.camera,
                    game_mode: if view.auction.scene.is_some() { 2 } else { 1 },
                    interface_mode: if view.strategic { 3 } else { 0 },
                    reply,
                };
                match sender.stall_send(request, openmt2001::stall_site!("channel send")) {
                    Ok(()) => view.quicksave_pending = Some(result),
                    Err(_) => banner.show_save_failed("session closed", now),
                }
                Outcome::None
            }
            Action::Load => {
                let profile_root = inspection
                    .as_ref()
                    .and_then(|view| view.save_profile_root.clone())
                    .or(menu_profile_root);
                let Some(root) = profile_root else {
                    banner.show_missing(now);
                    return Outcome::None;
                };
                match openmt2001::save_menu::quicksave_path(&root) {
                    Ok(Some(path)) => match preflight(&path) {
                        Ok(()) => Outcome::StartQuickLoad {
                            path,
                            profile_root: root,
                        },
                        Err(failure) => {
                            eprintln!("Quick-load refused: {failure}");
                            banner.show("Quick-load failed", refusal_detail(&failure), now);
                            Outcome::None
                        }
                    },
                    Ok(None) => {
                        banner.show_missing(now);
                        Outcome::None
                    }
                    Err(error) => {
                        eprintln!("Quick-load failed: {error}");
                        banner.show_load_failed(&error, now);
                        Outcome::None
                    }
                }
            }
        },
    }
}

pub(super) fn poll_reply(
    view: &mut Inspection,
    banner: &mut crate::autosave_notice::QuickSaveBanner,
    now: Instant,
) {
    let Some(receiver) = &view.quicksave_pending else {
        return;
    };
    let outcome = match receiver.try_recv() {
        Ok(result) => Some(result),
        Err(mpsc::TryRecvError::Empty) => None,
        Err(mpsc::TryRecvError::Disconnected) => Some(Err("Session closed before saving".into())),
    };
    if let Some(result) = outcome {
        match &result {
            Ok(path) => {
                eprintln!("Quick-saved V2 game: {}", path.display());
                banner.show_saved(now);
            }
            Err(error) => {
                eprintln!("Quick-save failed: {error}");
                banner.show_save_failed(error, now);
            }
        }
        view.quicksave_pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live_single_player() -> GuardContext {
        GuardContext {
            has_live_session: true,
            ..Default::default()
        }
    }

    fn native_save(cash: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        for value in [0x2000u32, 16, 7, 12, cash, 3, u32::MAX, 0] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    fn live_city(
        root: PathBuf,
    ) -> (
        Option<Inspection>,
        mpsc::Receiver<FreshRequest>,
        crate::autosave_notice::QuickSaveBanner,
    ) {
        let (sender, requests) = mpsc::channel();
        let mut view = super::super::camera_controls_tests::inspection();
        view._fresh_session = Some(sender);
        view.save_profile_root = Some(root);
        (
            Some(view),
            requests,
            crate::autosave_notice::QuickSaveBanner::default(),
        )
    }

    #[test]
    fn allows_save_and_load_in_normal_live_single_player_city() {
        let ctx = live_single_player();
        assert_eq!(evaluate(Action::Save, &ctx), Decision::Allow);
        assert_eq!(evaluate(Action::Load, &ctx), Decision::Allow);
    }

    #[test]
    fn ignores_f5_and_f9_while_typing_or_in_blocking_modals() {
        let cases = [
            GuardContext {
                has_live_session: false,
                ..live_single_player()
            },
            GuardContext {
                text_focused: true,
                ..live_single_player()
            },
            GuardContext {
                chat_open: true,
                ..live_single_player()
            },
            GuardContext {
                save_visible: true,
                ..live_single_player()
            },
            GuardContext {
                options_or_settings_visible: true,
                ..live_single_player()
            },
            GuardContext {
                prompt_blocking: true,
                ..live_single_player()
            },
            GuardContext {
                auction_visible: true,
                ..live_single_player()
            },
            GuardContext {
                result_or_stats_active: true,
                ..live_single_player()
            },
            GuardContext {
                tutorial_controls_disabled: true,
                ..live_single_player()
            },
            GuardContext {
                busy: true,
                ..live_single_player()
            },
        ];
        for ctx in cases {
            assert_eq!(evaluate(Action::Save, &ctx), Decision::Ignore, "{ctx:?}");
            assert_eq!(evaluate(Action::Load, &ctx), Decision::Ignore, "{ctx:?}");
        }
    }

    #[test]
    fn multiplayer_blocks_f5_and_f9_with_clear_notices() {
        let ctx = GuardContext {
            multiplayer: true,
            ..live_single_player()
        };
        assert_eq!(
            evaluate(Action::Load, &ctx),
            Decision::Notice {
                headline: "Quick-load disabled in multiplayer",
                detail: "Quick-save and quick-load are single-player only.",
            }
        );
        assert_eq!(
            evaluate(Action::Save, &ctx),
            Decision::Notice {
                headline: "Quick-save disabled in multiplayer",
                detail: "Manual saves are disabled in multiplayer games.",
            }
        );
    }

    #[test]
    fn tutorial_blocks_quicksave_with_notice_but_allows_quickload_when_controls_enabled() {
        let ctx = GuardContext {
            tutorial_session: true,
            ..live_single_player()
        };
        assert!(matches!(
            evaluate(Action::Save, &ctx),
            Decision::Notice {
                headline: "Quick-save disabled in tutorials",
                ..
            }
        ));
        assert_eq!(evaluate(Action::Load, &ctx), Decision::Allow);
    }

    #[test]
    fn typing_in_multiplayer_chat_silently_ignores_without_banner() {
        let ctx = GuardContext {
            multiplayer: true,
            chat_open: true,
            text_focused: true,
            ..live_single_player()
        };
        assert_eq!(evaluate(Action::Save, &ctx), Decision::Ignore);
        assert_eq!(evaluate(Action::Load, &ctx), Decision::Ignore);
    }

    #[test]
    fn live_city_f5_saves_and_f9_loads_round_trip_with_missing_notice_first() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("QUICKSAVE_LIVE_ROUNDTRIP");
        let root = openmt2001::save_menu::selected_profile_root(&scratch.0, b"QuickPlayer");
        let (mut inspection, requests, mut banner) = live_city(root.clone());
        let now = Instant::now();

        // F9 before any quick-save exists keeps the city alive and shows notice.
        let before = dispatch(
            Action::Load,
            &mut inspection,
            None,
            false,
            false,
            &mut banner,
            now,
            &|_| Ok(()),
        );
        assert_eq!(before, Outcome::None);
        assert_eq!(banner.headline(now).as_deref(), Some("No quick-save yet"));
        assert!(inspection.is_some());

        // Set a distinct strategic view and camera, then press F5.
        {
            let view = inspection.as_mut().unwrap();
            view.strategic = true;
            view.camera.eye = [42.0, 99.0, 128.0];
        }
        let save_outcome = dispatch(
            Action::Save,
            &mut inspection,
            None,
            false,
            false,
            &mut banner,
            now,
            &|_| Ok(()),
        );
        assert_eq!(save_outcome, Outcome::None);
        match requests.try_recv().unwrap() {
            FreshRequest::QuickSave {
                camera,
                game_mode,
                interface_mode,
                reply,
            } => {
                assert_eq!(camera.eye, [42.0, 99.0, 128.0]);
                assert_eq!(game_mode, 1);
                assert_eq!(interface_mode, 3);
                let path =
                    openmt2001::save_menu::write_quicksave(&root, &native_save(777)).unwrap();
                reply.send(Ok(path)).unwrap();
            }
            _ => panic!("expected FreshRequest::QuickSave"),
        }
        poll_reply(inspection.as_mut().unwrap(), &mut banner, now);
        assert_eq!(banner.headline(now).as_deref(), Some("Quick-saved"));
        assert!(inspection.as_ref().unwrap().quicksave_pending.is_none());

        // Pressing F9 now resolves quicksave.sav and returns StartQuickLoad.
        let load_outcome = dispatch(
            Action::Load,
            &mut inspection,
            None,
            false,
            false,
            &mut banner,
            now,
            &|_| Ok(()),
        );
        let expected_path = openmt2001::save_menu::quicksave_path(&root)
            .unwrap()
            .unwrap();
        assert_eq!(
            load_outcome,
            Outcome::StartQuickLoad {
                path: expected_path,
                profile_root: root,
            }
        );
    }

    /// The sections of a save as the loader reads them, then its terminator.
    fn save_bytes(sections: &[(u32, Vec<u8>)]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for (tag, payload) in sections {
            bytes.extend_from_slice(&tag.to_le_bytes());
            bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            bytes.extend_from_slice(payload);
        }
        bytes.extend_from_slice(&u32::MAX.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes
    }
    /// Everything `check_restorable` reads, for an executable whose
    /// compatibility record is `[7; 40]`.
    fn restorable_save(compatibility: [u8; 40], session_options: bool) -> Vec<u8> {
        let mut sections = vec![
            (1, compatibility.to_vec()),
            (0x2000, vec![0; 16]),
            (0x200, vec![0; 20]),
            (0x400, vec![0; 24]),
        ];
        if session_options {
            sections.push((0x40_0000, vec![0; 4]));
        }
        save_bytes(&sections)
    }
    fn check(bytes: &[u8], release: openmt2001::executable::release::Release) -> Option<String> {
        check_restorable(bytes, &[7; 40], release)
            .err()
            .map(|failure| format!("{failure:?}"))
    }

    #[test]
    fn a_quicksave_is_restorable_only_when_it_reads_as_a_save_of_this_game_version() {
        use openmt2001::executable::release::Release;
        let good = restorable_save([7; 40], true);
        assert_eq!(check(&good, Release::V1_4), None);
        // A save from another executable, even a whole one.
        assert_eq!(
            check(&restorable_save([8; 40], true), Release::V1_4).as_deref(),
            Some("Incompatible")
        );
        // The session option word every release after 1.0 writes.
        let without_options = restorable_save([7; 40], false);
        assert_eq!(
            check(&without_options, Release::V1_4).as_deref(),
            Some("Incompatible")
        );
        assert_eq!(check(&without_options, Release::V1_0), None);
        // Not a save, or cut short.
        for bytes in [
            Vec::new(),
            b"not a save at all".to_vec(),
            good[..good.len() - 5].to_vec(),
            native_save(5),
        ] {
            let failure = check(&bytes, Release::V1_4).expect("refused");
            assert!(
                failure.starts_with("Damaged") || failure == "Incompatible",
                "{failure}"
            );
        }
        // Without the level words the loader reads, it cannot be restored.
        let no_level = save_bytes(&[(1, vec![7; 40]), (0x200, vec![0; 20]), (0x400, vec![0; 24])]);
        assert!(
            check(&no_level, Release::V1_0)
                .unwrap()
                .starts_with("Damaged")
        );
    }

    #[test]
    fn f9_with_a_quicksave_that_cannot_be_restored_keeps_the_live_city_and_says_so() {
        use openmt2001::executable::release::Release;
        let scratch = openmt2001::fixtures::ScratchDirectory::new("QUICKSAVE_LIVE_REFUSED");
        let root = openmt2001::save_menu::selected_profile_root(&scratch.0, b"RefusedPlayer");
        let now = Instant::now();
        let preflight =
            |path: &Path| check_restorable(&std::fs::read(path).unwrap(), &[7; 40], Release::V1_4);
        let (mut inspection, requests, mut banner) = live_city(root.clone());
        for (bytes, words) in [
            (restorable_save([9; 40], true), "another game version"),
            (
                "this is not a save".as_bytes().to_vec(),
                "damaged or incomplete",
            ),
            (native_save(55), "another game version"),
        ] {
            // Written as found, not through the save writer, which would
            // refuse a file that is not a save: the point is a file in the
            // slot that is not one this game can restore.
            let saves = root.join("saves");
            std::fs::create_dir_all(&saves).unwrap();
            std::fs::write(saves.join("quicksave.sav"), &bytes).unwrap();
            let outcome = dispatch(
                Action::Load,
                &mut inspection,
                None,
                false,
                false,
                &mut banner,
                now,
                &preflight,
            );
            // The city that was running keeps running: no load starts, the
            // live session is still attached and nothing was asked of it.
            assert_eq!(outcome, Outcome::None);
            let view = inspection.as_ref().expect("the live city was kept");
            assert!(view._fresh_session.is_some() && view.quicksave_pending.is_none());
            assert!(requests.try_recv().is_err());
            let [headline, detail, _] = banner.lines(now).expect("a notice is shown");
            assert_eq!(headline, "Quick-load failed");
            assert!(detail.contains(words), "{detail}");
            assert!(detail.contains("Your game is untouched."), "{detail}");
        }
        // The same file is loaded once it is one this game can restore.
        let good = restorable_save([7; 40], true);
        openmt2001::save_menu::write_quicksave(&root, &good).unwrap();
        let outcome = dispatch(
            Action::Load,
            &mut inspection,
            None,
            false,
            false,
            &mut banner,
            now,
            &preflight,
        );
        assert!(
            matches!(outcome, Outcome::StartQuickLoad { .. }),
            "{outcome:?}"
        );
    }

    #[test]
    fn a_quicksave_that_cannot_be_read_at_all_is_a_notice_not_a_lost_city() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("QUICKSAVE_LIVE_UNREADABLE");
        let root = openmt2001::save_menu::selected_profile_root(&scratch.0, b"UnreadablePlayer");
        openmt2001::save_menu::write_quicksave(&root, &native_save(1)).unwrap();
        let now = Instant::now();
        let (mut inspection, _requests, mut banner) = live_city(root);
        let refuse = |_: &Path| {
            Err(crate::load::Failure::Unreadable(
                "quicksave.sav: Permission denied (os error 13)".into(),
            ))
        };
        let outcome = dispatch(
            Action::Load,
            &mut inspection,
            None,
            false,
            false,
            &mut banner,
            now,
            &refuse,
        );
        assert_eq!(outcome, Outcome::None);
        assert!(inspection.is_some());
        let [_, detail, _] = banner.lines(now).unwrap();
        assert!(detail.contains("could not be read"), "{detail}");
        assert!(detail.contains("permission"), "{detail}");
    }

    #[test]
    fn live_city_blocks_f5_and_f9_in_chat_save_dialog_options_and_multiplayer() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("QUICKSAVE_LIVE_GUARDS");
        let root = openmt2001::save_menu::selected_profile_root(&scratch.0, b"GuardPlayer");
        openmt2001::save_menu::write_quicksave(&root, &native_save(55)).unwrap();
        let now = Instant::now();

        // 1. Open Chat panel blocks both silently.
        let (mut inspection, requests, mut banner) = live_city(root.clone());
        inspection.as_mut().unwrap().chat_panel.open = true;
        for action in [Action::Save, Action::Load] {
            assert_eq!(
                dispatch(
                    action,
                    &mut inspection,
                    None,
                    false,
                    false,
                    &mut banner,
                    now,
                    &|_| Ok(()),
                ),
                Outcome::None
            );
            assert!(banner.headline(now).is_none());
            assert!(requests.try_recv().is_err());
        }

        // 2. Open Options / Save dialog blocks both silently.
        let (mut inspection, requests, mut banner) = live_city(root.clone());
        inspection.as_mut().unwrap().game_options.open = true;
        inspection.as_mut().unwrap().save_dialog.visible = true;
        for action in [Action::Save, Action::Load] {
            assert_eq!(
                dispatch(
                    action,
                    &mut inspection,
                    None,
                    false,
                    false,
                    &mut banner,
                    now,
                    &|_| Ok(()),
                ),
                Outcome::None
            );
            assert!(banner.headline(now).is_none());
            assert!(requests.try_recv().is_err());
        }

        // 3. Connected multiplayer blocks F5 and F9 with explicit notices.
        let (mut inspection, requests, mut banner) = live_city(root);
        inspection.as_mut().unwrap().connected = true;
        assert_eq!(
            dispatch(
                Action::Load,
                &mut inspection,
                None,
                false,
                false,
                &mut banner,
                now,
                &|_| Ok(()),
            ),
            Outcome::None
        );
        assert_eq!(
            banner.headline(now).as_deref(),
            Some("Quick-load disabled in multiplayer")
        );
        assert_eq!(
            dispatch(
                Action::Save,
                &mut inspection,
                None,
                false,
                false,
                &mut banner,
                now,
                &|_| Ok(()),
            ),
            Outcome::None
        );
        assert_eq!(
            banner.headline(now).as_deref(),
            Some("Quick-save disabled in multiplayer")
        );
        assert!(requests.try_recv().is_err());
    }
}

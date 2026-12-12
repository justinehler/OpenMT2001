//! Guard logic and live-city dispatch for instant Quick-Save (`F5`) and
//! Quick-Load (`F9`).
//!
//! Kept modular so every modal, text-input, tutorial, multiplayer, and
//! round-trip file boundary is directly tested without requiring a GPU window.
use super::*;
use openmt2001::stall::SenderExt;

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
                headline: "Quick-load is unavailable in multiplayer",
                detail: "Quick-save and quick-load are single-player only.",
            },
            Action::Save => Decision::Notice {
                headline: "Quick-save is unavailable in multiplayer",
                detail: "Save Game is disabled in a network game.",
            },
        };
    }
    if action == Action::Save {
        if ctx.tutorial_session {
            return Decision::Notice {
                headline: "Quick-save is unavailable in tutorials",
                detail: "Manual saving is disabled during tutorials.",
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

pub(super) fn dispatch(
    action: Action,
    inspection: &mut Option<Inspection>,
    menu_profile_root: Option<PathBuf>,
    loading: bool,
    pending_load: bool,
    banner: &mut crate::autosave_notice::QuickSaveBanner,
    now: Instant,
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
                    Ok(Some(path)) => Outcome::StartQuickLoad {
                        path,
                        profile_root: root,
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
                headline: "Quick-load is unavailable in multiplayer",
                detail: "Quick-save and quick-load are single-player only.",
            }
        );
        assert_eq!(
            evaluate(Action::Save, &ctx),
            Decision::Notice {
                headline: "Quick-save is unavailable in multiplayer",
                detail: "Save Game is disabled in a network game.",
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
                headline: "Quick-save is unavailable in tutorials",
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
        );
        assert_eq!(before, Outcome::None);
        assert_eq!(banner.headline(now).as_deref(), Some("No quick-save found"));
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
                    now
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
                    now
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
                now
            ),
            Outcome::None
        );
        assert_eq!(
            banner.headline(now).as_deref(),
            Some("Quick-load is unavailable in multiplayer")
        );
        assert_eq!(
            dispatch(
                Action::Save,
                &mut inspection,
                None,
                false,
                false,
                &mut banner,
                now
            ),
            Outcome::None
        );
        assert_eq!(
            banner.headline(now).as_deref(),
            Some("Quick-save is unavailable in multiplayer")
        );
        assert!(requests.try_recv().is_err());
    }
}

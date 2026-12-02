//! Regressions through the live Intro input entry points with invented controls.
use super::*;
use winit::event::MouseButton;

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; input is invented"]
fn auction_right_override_retains_release_arming_without_feedback() {
    chat_input_tests::with_intro(|intro| {
        *intro.menu.as_mut().unwrap().auction_input_test_assets() =
            crate::auction_panel::Assets::input_test_fixture();
        let view = intro.inspection.as_mut().unwrap();
        view.auction.scene = Some((PreparedScene::default(), false));
        let auction = openmt2001::auction_panel::Auction {
            visible: true,
            hidden_bid_toggle_enabled: true,
            controls: crate::auction_controls::State {
                buttons_enabled: 0b1_1111,
                ..Default::default()
            },
            ..Default::default()
        };
        view.live_status.as_mut().unwrap().auction = Some(auction.clone());
        let (sender, requests) = mpsc::channel();
        view._fresh_session = Some(sender);
        for index in 0..6 {
            let point = [
                if index == 5 {
                    190.
                } else {
                    20. + index as f64 * 30.
                },
                30.,
            ];
            intro.inspection_cursor(point, [640, 480]);
            // An interrupted press remains armed after both right edges.
            intro.inspection_mouse(MouseButton::Left, true);
            intro.inspection_mouse(MouseButton::Right, true);
            let view = intro.inspection.as_mut().unwrap();
            assert!(view.auction_panel.tutorial_control_pressed());
            assert!(
                !view
                    .auction_panel
                    .button_feedback(
                        intro.menu.as_ref().unwrap().auction_panel_assets(),
                        &auction,
                        None
                    )
                    .1
            );
            intro.inspection_mouse(MouseButton::Right, false);
            intro.inspection_mouse(MouseButton::Left, false);
            assert!(
                matches!(requests.try_recv(), Ok(FreshRequest::AuctionButton(i)) if i == index)
            );
            // No press or release is dispatched while the override is held.
            intro.inspection_mouse(MouseButton::Right, true);
            intro.inspection_mouse(MouseButton::Left, true);
            intro.inspection_mouse(MouseButton::Left, false);
            assert!(requests.try_recv().is_err());
            intro.inspection_mouse(MouseButton::Right, false);
            intro.inspection_mouse(MouseButton::Left, false);
            assert!(requests.try_recv().is_err());
        }
    });
}

fn present(intro: &mut Intro) {
    camera_live::focus::present(
        intro.inspection.as_mut().unwrap(),
        &intro.assets,
        intro.menu.as_ref(),
        &intro.renderer,
    )
    .unwrap();
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; input is invented"]
fn strategic_secondary_captions_stay_cleared_through_right_hold() {
    chat_input_tests::with_intro(|intro| {
        let view = intro.inspection.as_mut().unwrap();
        view.strategic = true;
        view.locator = Some(crate::locator::Locator::caption_input_fixture());
        let assets = intro.menu.as_ref().unwrap().locator_assets();
        let locator = view.locator.as_ref().unwrap();
        let mut targets = Vec::new();
        for action in [
            crate::locator::Action::City,
            crate::locator::Action::Player,
            crate::locator::Action::Toggle,
            crate::locator::Action::Poll,
        ] {
            let id = crate::locator::icon_tooltip(action).unwrap();
            let point = (1..480)
                .flat_map(|y| (1..640).map(move |x| [x, y]))
                .find(|p| locator.icon_tooltip_at(assets, p.map(|v| v * 2)) == Some(id))
                .expect("invented strategic fixture must expose each side icon");
            targets.push((point, Some(id)));
        }
        let portrait = (1..480)
            .flat_map(|y| (1..640).map(move |x| [x, y]))
            .find(|p| locator.player_hint_at(assets, p.map(|v| v * 2)).is_some())
            .expect("invented finance page must expose the participant portrait");
        targets.push((portrait, None));
        for (point, identifier) in targets {
            intro.inspection_cursor(point.map(f64::from), [640, 480]);
            present(intro);
            for _ in 0..26 {
                intro.inspection.as_mut().unwrap().camera_focus.advance();
            }
            present(intro);
            let view = intro.inspection.as_ref().unwrap();
            if let Some(id) = identifier {
                assert_eq!(view.tooltip_state.unwrap().0, id);
            } else {
                assert!(view.camera_focus.inline_caption().is_some());
            }
            intro.inspection_mouse(MouseButton::Right, true);
            for _ in 0..32 {
                intro.inspection_cursor(point.map(f64::from), [640, 480]);
                intro.inspection.as_mut().unwrap().camera_focus.advance();
                present(intro);
                let view = intro.inspection.as_ref().unwrap();
                assert!(view.camera_focus.caption().is_none());
                assert!(view.tooltip_state.is_none());
                assert!(view.camera_focus.inline_caption().is_none());
            }
            intro.inspection_mouse(MouseButton::Right, false);
            present(intro);
            for _ in 0..25 {
                intro.inspection.as_mut().unwrap().camera_focus.advance();
            }
            present(intro);
            let view = intro.inspection.as_ref().unwrap();
            assert!(view.tooltip_state.is_none());
            assert!(view.camera_focus.inline_caption().is_none());
            intro.inspection.as_mut().unwrap().camera_focus.advance();
            present(intro);
            let view = intro.inspection.as_ref().unwrap();
            if let Some(id) = identifier {
                assert_eq!(view.tooltip_state.unwrap().0, id);
            } else {
                assert!(view.camera_focus.inline_caption().is_some());
            }
        }
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; input is invented"]
fn tutorial_enabled_business_captions_survive_global_disable_and_notice() {
    chat_input_tests::with_intro(|intro| {
        let (business, operations) = crate::business_view::caption_input_fixture();
        *intro.menu.as_mut().unwrap().business_caption_test_assets() = business;
        let occupied_point = (0..480)
            .flat_map(|y| (0..640).map(move |x| [x, y]))
            .find(|p| {
                intro
                    .menu
                    .as_ref()
                    .unwrap()
                    .prompt_assets()
                    .input_occupied(p.map(|v| v as f32), [0.; 2])
            })
            .unwrap();
        let view = intro.inspection.as_mut().unwrap();
        view.operations = operations;
        view.details_visible = true;
        view.detail_bounds = [500., 400., 520., 420.];
        let status = view.live_status.as_mut().unwrap();
        status.tutorial_session = true;
        status.tutorial_controls.all_disabled = true;
        status
            .tutorial_interaction
            .position_prompt_parts(Some(900.), Some(600.));
        view.prompts.submit(crate::prompt::Request {
            script: None,
            dialog: None,
            title: 0,
            body: 0,
            dismissal_id: 17,
            card: None,
        });
        for (target, point) in [
            (0, [40, 80]),
            (1, [40, 130]),
            (2, [40, 180]),
            (3, [40, 230]),
            (4, [40, 280]),
            (5, [40, 330]),
            (100, [180, 420]),
            (101, [240, 420]),
        ] {
            let control = if target < 6 {
                9 + target as u32
            } else {
                15 + (target - 100) as u32
            };
            let view = intro.inspection.as_mut().unwrap();
            view.operations.mode = 0;
            view.operations.info = 0;
            view.camera_focus.clear_child();
            view.live_status
                .as_mut()
                .unwrap()
                .tutorial_enabled_controls
                .clear();
            intro.inspection_cursor(point.map(|v| f64::from(v) * 0.5), [640, 480]);
            present(intro);
            assert!(
                intro
                    .inspection
                    .as_ref()
                    .unwrap()
                    .panel_tooltip(intro.menu.as_ref().unwrap(), &[])
                    .is_none()
            );
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .tutorial_enabled_controls
                .push(control);
            present(intro);
            for _ in 0..26 {
                intro.inspection.as_mut().unwrap().camera_focus.advance();
            }
            present(intro);
            let view = intro.inspection.as_ref().unwrap();
            let caption = view
                .panel_tooltip(intro.menu.as_ref().unwrap(), &[])
                .unwrap();
            assert_eq!(
                caption.0,
                camera_live::focus::ChildKey::BusinessControl(target)
            );
            assert_eq!(view.tooltip_state.unwrap().0, caption.1);
            intro.inspection_mouse(MouseButton::Left, true);
            intro.inspection_mouse(MouseButton::Left, false);
            let view = intro.inspection.as_mut().unwrap();
            view.operations.mode = 0;
            view.operations.info = 0;
            view.live_status
                .as_mut()
                .unwrap()
                .tutorial_interaction
                .position_prompt_parts(
                    Some(point[0] as f32 * 0.5 - occupied_point[0] as f32),
                    Some(point[1] as f32 * 0.5 - occupied_point[1] as f32),
                );
            present(intro);
            assert!(
                intro
                    .inspection
                    .as_ref()
                    .unwrap()
                    .panel_tooltip(intro.menu.as_ref().unwrap(), &[])
                    .is_none()
            );
            intro
                .inspection
                .as_mut()
                .unwrap()
                .live_status
                .as_mut()
                .unwrap()
                .tutorial_interaction
                .position_prompt_parts(Some(900.), Some(600.));
        }
    });
}

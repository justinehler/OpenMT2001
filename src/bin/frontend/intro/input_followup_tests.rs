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

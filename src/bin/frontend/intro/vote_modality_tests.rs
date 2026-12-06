//! The open nightly vote panel owns the pointer only inside its frame
//! (0x43c8e0 hit-tests the frame bounds and never sets always-hit). Everything
//! else keeps working around it. Supplied assets construct the host; invented
//! snapshot, no window.
use super::panel_feedback_tests::with_intro;
use super::*;
use winit::event::MouseButton;

const SIZE: [u32; 2] = [1280, 960];

fn grid() -> impl Iterator<Item = [i32; 2]> {
    (0..960)
        .step_by(4)
        .flat_map(|y| (0..1280).step_by(4).map(move |x| [x, y]))
}

fn half(p: [i32; 2]) -> [f32; 2] {
    p.map(|v| v as f32 * 0.5)
}

fn open_vote_panel(intro: &mut Intro) -> mpsc::Receiver<FreshRequest> {
    let mut status = crate::live_host::Status::routing_test_fixture();
    status.time_display.visible = true;
    status.market_share = Some(crate::market_share_panel::Snapshot {
        objective: 11,
        rows: std::array::from_fn(|_| None),
        candidate: None,
        notice: 13,
    });
    let view = intro.inspection.as_mut().unwrap();
    view.live_status = Some(status);
    let (sender, requests) = mpsc::channel();
    view._fresh_session = Some(sender);
    requests
}

fn cursor(intro: &mut Intro, p: [i32; 2]) {
    intro.inspection_cursor(p.map(f64::from), SIZE);
}

fn captured(intro: &mut Intro, p: [i32; 2]) -> bool {
    cursor(intro, p);
    intro
        .inspection
        .as_ref()
        .unwrap()
        .market_share_captures_pointer()
}

fn button_point(intro: &Intro) -> [i32; 2] {
    let assets = intro.menu.as_ref().unwrap().market_share_assets();
    grid().find(|p| assets.button_at(half(*p))).unwrap()
}

fn outside_point(intro: &Intro) -> [i32; 2] {
    let assets = intro.menu.as_ref().unwrap().market_share_assets();
    grid().find(|p| !assets.captures(half(*p))).unwrap()
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented snapshot through Intro input"]
fn vote_panel_captures_the_pointer_only_inside_its_frame() {
    with_intro(|intro| {
        let _requests = open_vote_panel(intro);
        let (inside, outside) = (button_point(intro), outside_point(intro));
        assert!(captured(intro, inside));
        assert!(!captured(intro, outside));
        assert!(captured(intro, inside));
        // 4342c0 rejects every hit while the right button is down, so the
        // frame stops owning the pointer until that button is released.
        intro.inspection_mouse(MouseButton::Right, true);
        assert!(
            !intro
                .inspection
                .as_ref()
                .unwrap()
                .market_share_captures_pointer()
        );
        intro.inspection_mouse(MouseButton::Right, false);
        assert!(captured(intro, inside));
        // No panel at all: nothing is captured.
        intro
            .inspection
            .as_mut()
            .unwrap()
            .live_status
            .as_mut()
            .unwrap()
            .market_share = None;
        assert!(
            !intro
                .inspection
                .as_ref()
                .unwrap()
                .market_share_captures_pointer()
        );
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented snapshot through Intro input"]
fn vote_panel_leaves_keys_and_the_camera_hotkeys_alone() {
    with_intro(|intro| {
        let _requests = open_vote_panel(intro);
        let view = intro.inspection.as_ref().unwrap();
        // The camera hotkey gate (Tab, Home, F, G) and the camera key gate
        // ignore the open panel: nothing in 0x4ba580 reads it.
        assert!(!camera_live::flight::modal(view));
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented snapshot through Intro input"]
fn vote_panel_leaves_the_speed_buttons_outside_its_frame_alone() {
    with_intro(|intro| {
        let _requests = open_vote_panel(intro);
        let time = &intro.assets.time_panel;
        let hover = |intro: &mut Intro, p: [i32; 2]| {
            cursor(intro, p);
            let view = intro.inspection.as_ref().unwrap();
            view.time_tooltip(&intro.assets.time_panel).is_some()
        };
        // Every clock control the pointer can reach outside the frame still
        // answers; the ones under the frame (if any) do not.
        let reachable: Vec<_> = grid()
            .filter(|p| time.button_in_mode(half(*p), false).is_some())
            .collect();
        assert!(!reachable.is_empty(), "the clock has controls");
        let (outside, inside): (Vec<_>, Vec<_>) = reachable.into_iter().partition(|p| {
            !intro
                .menu
                .as_ref()
                .unwrap()
                .market_share_assets()
                .captures(half(*p))
        });
        assert!(
            !outside.is_empty(),
            "the vote frame does not cover the whole clock"
        );
        // Tooltips need a caption id for the button; at least one outside
        // control must produce it, and none under the frame may.
        let any_outside = outside.iter().any(|p| hover(intro, *p));
        assert!(any_outside, "clock tooltips work outside the vote frame");
        assert!(inside.iter().all(|p| !hover(intro, *p)));
    });
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU; invented snapshot through Intro input"]
fn vote_panel_does_not_swallow_clicks_outside_its_frame_or_camera_drags() {
    with_intro(|intro| {
        let requests = open_vote_panel(intro);
        let (inside, outside) = (button_point(intro), outside_point(intro));
        // A click that starts and ends outside the frame never reaches the
        // confirm button.
        cursor(intro, outside);
        intro.inspection_mouse(MouseButton::Left, true);
        intro.inspection_mouse(MouseButton::Left, false);
        assert!(requests.try_recv().is_err());
        // The confirm button still works, once.
        cursor(intro, inside);
        intro.inspection_mouse(MouseButton::Left, true);
        assert!(requests.try_recv().is_err(), "press does not dismiss");
        intro.inspection_mouse(MouseButton::Left, false);
        assert!(matches!(
            requests.try_recv(),
            Ok(FreshRequest::DismissMarketShare)
        ));
        // A right-button drag moves the camera accumulator with the panel up.
        cursor(intro, outside);
        intro.inspection_mouse(MouseButton::Right, true);
        cursor(intro, [outside[0] + 40, outside[1]]);
        assert_ne!(
            intro.inspection.as_ref().unwrap().drag,
            [0, 0],
            "the camera drag runs while the panel is open"
        );
        intro.inspection_mouse(MouseButton::Right, false);
    });
}

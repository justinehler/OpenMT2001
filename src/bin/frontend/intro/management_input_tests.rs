//! CPU regressions through the management routes called by Intro's live handlers.
use super::*;

fn fixture() -> (Assets, Box<Inspection>) {
    let (assets, mut operations) = crate::business_view::candidate_input_fixture();
    operations.mode = 3;
    let mut view = Box::new(
        camera_live::host_primary_containing_tests::inspection_products(
            Scene::routing_test_fixture(),
            [0.; 4],
            [0.; 4],
            [0.; 4],
            crate::auction_audio::Assets::routing_test_fixture(),
            crate::transport_audio::Assets::routing_test_fixture(),
            crate::era_audio::Assets::routing_test_fixture(),
            crate::gameplay_sound::Assets::default(),
        ),
    );
    view.operations = operations;
    (assets, view)
}

fn pointer(view: &mut Inspection, point: [i32; 2]) {
    // The window stores 1280x960 UI coordinates; management uses 640x480.
    view.pointer = Some(point.map(|p| p * 2));
}

#[test]
fn candidate_tap_waits_for_held_service_and_drag_follows_enabled_rows() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (assets, mut view) = fixture();
            let top = assets.layout.list_top as i32;
            pointer(&mut view, [20, top + 5]);
            assert!(mouse(&mut view, &assets, MouseButton::Left, true));
            assert_eq!(view.operations.selected, None);
            mouse(&mut view, &assets, MouseButton::Left, false);
            held(&mut view, &assets);
            assert_eq!(
                view.operations.selected, None,
                "an unserviced tap selects nothing"
            );
            mouse(&mut view, &assets, MouseButton::Left, true);
            held(&mut view, &assets);
            assert_eq!(view.operations.selected, Some(0));
            pointer(&mut view, [20, top + 15]);
            view.operations
                .pointer(&assets, Some([20., (top + 15) as f32]));
            assert_eq!(
                view.operations.selected,
                Some(0),
                "motion alone does not select"
            );
            held(&mut view, &assets);
            assert_eq!(view.operations.selected, Some(1));
            pointer(&mut view, [300, 400]);
            held(&mut view, &assets);
            assert_eq!(
                view.operations.selected,
                Some(1),
                "outside the list retains the quote"
            );
            mouse(&mut view, &assets, MouseButton::Left, false);
            pointer(&mut view, [20, top + 25]);
            held(&mut view, &assets);
            assert_eq!(
                view.operations.selected,
                Some(1),
                "release ends selection tracking"
            );
            mouse(&mut view, &assets, MouseButton::Left, true);
            view.operations
                .inspection
                .as_mut()
                .unwrap()
                .permissions
                .convert = false;
            held(&mut view, &assets);
            assert_eq!(
                view.operations.selected,
                Some(1),
                "disabled list cannot change choice"
            );
            view.details_visible = false;
            held(&mut view, &assets);
            assert!(
                !view.operations.captured(),
                "hidden panel cancels the gesture"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn track_tap_and_motion_wait_for_held_service() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            let (assets, mut view) = fixture();
            pointer(&mut view, [188, 200]);
            assert!(mouse(&mut view, &assets, MouseButton::Left, true));
            assert_eq!(view.operations.scroll, 0);
            mouse(&mut view, &assets, MouseButton::Left, false);
            held(&mut view, &assets);
            assert_eq!(
                view.operations.scroll, 0,
                "unserviced track tap leaves position alone"
            );
            mouse(&mut view, &assets, MouseButton::Left, true);
            held(&mut view, &assets);
            let middle = view.operations.scroll;
            assert!(middle > 0);
            pointer(&mut view, [188, 400]);
            view.operations.pointer(&assets, Some([188., 400.]));
            assert_eq!(
                view.operations.scroll, middle,
                "motion alone leaves position alone"
            );
            held(&mut view, &assets);
            let bottom = view.operations.scroll;
            assert!(
                bottom > middle,
                "captured track follows an outside hold and clamps"
            );
            mouse(&mut view, &assets, MouseButton::Left, false);
            pointer(&mut view, [188, 110]);
            held(&mut view, &assets);
            assert_eq!(view.operations.scroll, bottom, "release ends track capture");
        })
        .unwrap()
        .join()
        .unwrap();
}

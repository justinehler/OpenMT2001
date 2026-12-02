use super::*;
use crate::locator::strategic::retained_input_tests;
use openmt2001::lua4::Runtime;

fn route<'a>(locator: &'a mut Locator, assets: &'a Assets, point: [i32; 2]) -> Route<'a> {
    Route {
        locator,
        assets,
        point: Some(point),
        enabled: true,
        right_held: false,
    }
}

fn callbacks(locator: &mut Locator, script: &mut Runtime) {
    if let Some(control) = locator.take_tutorial_control() {
        script
            .call(
                "CATCHEVENT_TutorialEvent",
                &[control as f64],
                &mut |_, _| unreachable!(),
            )
            .unwrap();
    }
}

fn with_stack(test: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(test)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn locator_hold_keeps_later_instructions_waiting_for_separate_actions() {
    with_stack(|| {
        let (mut locator, assets) = retained_input_tests::fixture();
        locator.strategic_mut().unwrap().tab = 2;
        locator.publish_strategic().unwrap();
        let scene = Scene::routing_test_fixture();
        let mut script = Runtime::new().unwrap();
        // Deliberately accept every tutorial callback: a spurious row callback
        // must fail this regression even when the script keeps control31 enabled.
        // All instructions and list data are authored fixtures.
        script
            .execute(
                "locator instruction sequence",
                "step=0; function CATCHEVENT_TutorialEvent(control) step=step+1 end".as_bytes(),
                &mut |_, _| unreachable!(),
            )
            .unwrap();
        let enabled = [20, 23, 25, 26, 31];
        for (index, (point, control)) in [
            ([165, 75], 25), // business page
            ([225, 75], 26), // commodity page
            ([32, 274], 23), // poll tab
            ([32, 130], 20), // city/block tab
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                locator.tutorial_control_at(&assets, Some(point)),
                Some(control)
            );
            assert!(
                route(&mut locator, &assets, point)
                    .button(&scene, true)
                    .is_some()
            );
            for _ in 0..24 {
                route(&mut locator, &assets, point).held(Some(&enabled));
                callbacks(&mut locator, &mut script);
                assert_eq!(script.number("step").unwrap(), Some(index as f64));
            }
            route(&mut locator, &assets, point).button(&scene, false);
            callbacks(&mut locator, &mut script);
            let advances = Some((index + 1) as f64);
            assert_eq!(script.number("step").unwrap(), advances);
            if index < 2 {
                // The second invented row stands in for the reported locator
                // entry. Exercise the same button and held routes as the window.
                let row = [100, 210];
                assert_eq!(locator.tutorial_control_at(&assets, Some(row)), Some(31));
                route(&mut locator, &assets, row).button(&scene, true);
                for _ in 0..24 {
                    route(&mut locator, &assets, row).pointer();
                    route(&mut locator, &assets, row).held(Some(&enabled));
                    callbacks(&mut locator, &mut script);
                    assert_eq!(script.number("step").unwrap(), advances);
                }
                let state = locator.strategic().unwrap();
                assert_eq!(
                    if index == 0 {
                        state.business_index
                    } else {
                        state.commodity_index
                    },
                    1,
                    "the held row still selects its actual filter"
                );
                route(&mut locator, &assets, row).button(&scene, false);
                callbacks(&mut locator, &mut script);
                assert_eq!(script.number("step").unwrap(), advances);
            }
        }
    });
}

#[test]
fn held_locator_rows_recheck_current_control_admission_each_pass() {
    with_stack(|| {
        for page in [1, 2] {
            let (mut locator, assets) = retained_input_tests::fixture();
            let state = locator.strategic_mut().unwrap();
            state.tab = 2;
            state.business_page = page;
            locator.publish_strategic().unwrap();
            let scene = Scene::routing_test_fixture();
            let row = [100, 210];
            route(&mut locator, &assets, row).button(&scene, true);
            for _ in 0..12 {
                route(&mut locator, &assets, row).held(Some(&[26]));
            }
            let selected = |locator: &Locator| {
                let state = locator.strategic().unwrap();
                if page == 1 {
                    state.selected_business_row
                } else {
                    state.selected_commodity_row
                }
            };
            assert_eq!(selected(&locator), Some(0), "disabled list cannot select");
            route(&mut locator, &assets, row).held(Some(&[31]));
            assert_eq!(selected(&locator), Some(1));
            // After a script transition disables the list, even moving to the
            // other enabled row during this same hold must leave it unchanged.
            let other = [100, 190];
            for _ in 0..12 {
                route(&mut locator, &assets, other).held(Some(&[]));
            }
            assert_eq!(selected(&locator), Some(1));
            route(&mut locator, &assets, other).held(Some(&[31]));
            assert_eq!(selected(&locator), Some(0));
            assert_eq!(locator.take_tutorial_control(), None);
            route(&mut locator, &assets, other).button(&scene, false);
            route(&mut locator, &assets, row).held(None);
            assert_eq!(selected(&locator), Some(0), "release ends row sampling");
        }
    });
}

#[test]
fn locator_row_holds_respect_panel_and_secondary_button_gates() {
    with_stack(|| {
        let (mut locator, assets) = retained_input_tests::fixture();
        let state = locator.strategic_mut().unwrap();
        state.tab = 2;
        state.business_page = 1;
        locator.publish_strategic().unwrap();
        let scene = Scene::routing_test_fixture();
        let row = [100, 210];
        route(&mut locator, &assets, row).button(&scene, true);
        for secondary in [false, true] {
            let mut input = route(&mut locator, &assets, row);
            input.enabled = secondary;
            input.right_held = secondary;
            input.held(Some(&[31]));
            assert_eq!(locator.strategic().unwrap().selected_business_row, Some(0));
        }
        route(&mut locator, &assets, row).held(Some(&[31]));
        assert_eq!(locator.strategic().unwrap().selected_business_row, Some(1));
        assert_eq!(locator.take_tutorial_control(), None);
    });
}

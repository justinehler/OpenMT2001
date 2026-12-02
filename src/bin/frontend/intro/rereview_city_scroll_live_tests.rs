//! City-list retention reached through live window input and snapshot handoff.
use super::*;
use crate::locator::refresh_ui_tests::{
    city_scroll_input_fixture, city_scroll_input_points, city_scroll_origins,
};
use winit::event::MouseButton;

fn page(intro: &mut Intro, point: [f64; 2]) {
    intro.inspection_cursor(point, [1280, 960]);
    for down in [true, false] {
        intro.inspection_mouse(MouseButton::Left, down);
    }
}
fn reports(state: &mut crate::locator::Locator, reverse: bool, remove: bool) {
    let mut ids = (0..40).collect::<Vec<_>>();
    if reverse {
        ids.reverse();
    }
    if remove {
        ids.retain(|&id| id != 3 && id != 5);
    }
    state.attach_prestige(Some(crate::city_prestige::Prestige {
        rows: ids
            .iter()
            .copied()
            .map(crate::city_prestige::Row::Block)
            .collect(),
        values: [0.; 52],
        overlay_categories: ids.clone(),
    }));
    state.attach_ownership(Some(crate::city_ownership::Ownership {
        groups: vec![ids],
        badges: [crate::ownership_badges::Badge {
            character: None,
            remaining: 0,
        }; 52],
    }));
}

#[test]
#[ignore = "requires supplied host assets and an offscreen GPU"]
fn live_city_pages_keep_numeric_offsets_across_reordered_and_shortened_snapshots() {
    cursor_input_tests::with_intro(|intro| {
        let (assets, mut state) = city_scroll_input_fixture();
        let points = city_scroll_input_points(&assets);
        reports(&mut state, false, false);
        *intro.menu.as_mut().unwrap().locator_caption_test_assets() = assets;
        let view = intro.inspection.as_mut().unwrap();
        view.strategic = true;
        view.locator = Some(state);
        for (index, offset) in [(1, 3), (3, 6)] {
            page(intro, points[index]);
            intro.inspection_cursor(points[4], [1280, 960]);
            intro.inspection_scroll(offset);
        }
        page(intro, points[0]);
        assert_eq!(
            city_scroll_origins(intro.inspection.as_ref().unwrap().locator.as_ref().unwrap()),
            [3, 6]
        );
        for remove in [false, true] {
            let (_, mut next) = city_scroll_input_fixture();
            reports(&mut next, true, remove);
            next.retain_refresh_ui_from(
                intro.inspection.as_ref().unwrap().locator.as_ref().unwrap(),
                [19; 2],
                &[],
                &[],
            )
            .unwrap();
            intro.inspection.as_mut().unwrap().locator = Some(next);
            for index in [1, 3, 0] {
                page(intro, points[index]);
            }
            assert_eq!(
                city_scroll_origins(intro.inspection.as_ref().unwrap().locator.as_ref().unwrap()),
                [3, 6]
            );
        }
        let view = intro.inspection.as_mut().unwrap();
        let mut next = city_scroll_input_fixture().1;
        reports(&mut next, false, false);
        next.attach_prestige(Some(crate::city_prestige::Prestige {
            rows: vec![],
            values: [0.; 52],
            overlay_categories: vec![],
        }));
        next.attach_ownership(None);
        next.retain_refresh_ui_from(view.locator.as_ref().unwrap(), [19; 2], &[], &[])
            .unwrap();
        view.locator = Some(next);
        assert_eq!(city_scroll_origins(view.locator.as_ref().unwrap()), [0, 0]);
    });
}

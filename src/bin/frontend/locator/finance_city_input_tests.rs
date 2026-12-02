//! Invented resources through the same strategic input route as the window.
use super::*;
#[path = "../intro/locator_input.rs"]
mod live_route;
use live_route::Route;

fn fixture() -> (Assets, Locator, Scene) {
    let mut assets = people_entry_tests::synthetic_assets();
    assets.scrollbar = [179., 80., 195., 295.];
    assets.tab = ui::synthetic_text_font(5, 7);
    assets.fonts = vec![Surface::solid()];
    assets.city_header = [35., 47., 190., 60.];
    assets.strings = vec![vec![33]; 2300];
    assets.strings[1446] = vec![b'%' - 32, b's' - 32];
    assets.text_palette = [0xffffffff; 18];
    for (i, button) in assets.player_buttons[0].iter_mut().enumerate() {
        button.pixels = vec![100 + i as u8, 0, 0, 255];
    }
    for arrows in &mut assets.people_arrows {
        for (i, arrow) in arrows.iter_mut().enumerate() {
            arrow.pixels = vec![200 + i as u8, 0, 0, 255];
        }
    }
    let mut record = [0; 440];
    record[0xc] = 1;
    let mut state = refresh_ui_tests::fresh();
    state.player = crate::player_info::State::new(&[record, record]).unwrap();
    state
        .player
        .set_visible_rows(assets.finance_layout().list.visible_rows());
    state.player_info = true;
    state.open = true;
    (assets, state, Scene::routing_test_fixture())
}
fn center([l, t, r, b]: [f32; 4]) -> [i32; 2] {
    [(l + r) as i32, (t + b) as i32]
}
fn route<'a>(state: &'a mut Locator, assets: &'a Assets, point: [i32; 2]) -> Route<'a> {
    Route {
        locator: state,
        assets,
        point: Some(point),
        enabled: true,
        right_held: false,
    }
}
fn images(assets: &Assets, state: &Locator) -> Vec<u8> {
    let mut fonts = [Surface::solid()];
    assets
        .player_report(state, &mut fonts)
        .unwrap()
        .iter()
        .filter_map(|s| s.pixels.first().copied())
        .collect()
}

#[test]
fn finance_pointer_uses_hover_images_and_keeps_the_selected_portrait() {
    let (assets, mut state, scene) = fixture();
    for rect in assets.player_period_rects() {
        let point = center(rect);
        route(&mut state, &assets, point).pointer();
        assert!(matches!(state.hover, Some(Action::PeriodStep(_))));
        assert!(images(&assets, &state).contains(&201));
        let today = state.player.today;
        route(&mut state, &assets, point).button(&scene, true);
        assert_eq!(state.player.today, today);
        assert!(images(&assets, &state).contains(&202));
        route(&mut state, &assets, point).button(&scene, false);
        assert_ne!(state.player.today, today);
    }
    for (position, expected) in [(0, 103), (1, 101)] {
        let point = center(assets.city_modes.buttons[position]);
        route(&mut state, &assets, point).pointer();
        assert!(
            matches!(state.hover, Some(Action::PlayerSelect { position: p, .. }) if p == position)
        );
        let painted = images(&assets, &state);
        assert_eq!(painted.iter().filter(|&&v| v == expected).count(), 1);
    }
    route(&mut state, &assets, [1000, 800]).pointer();
    assert_eq!(state.hover, None);
    assert!(!images(&assets, &state).contains(&101));
}

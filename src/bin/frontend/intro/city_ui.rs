//! The city HUD belongs to the primary group; statistics and Options own the
//! secondary group in mode4 (49dcb0/4b5370). Keep the retained city view intact.
use crate::stats_panel;

/// A surviving prompt keeps its own hit area after dismissal enables the city tree.
pub(crate) fn prompt_captures(prompts: &crate::prompt::SharedState, occupied: bool) -> bool {
    prompts.blocks_controls() || occupied
}

#[derive(Clone, Copy)]
pub(crate) struct Layers {
    options: bool,
    pub statistics: bool,
}

pub(crate) enum MouseRoute {
    City,
    Statistics(Option<stats_panel::Action>),
}

impl Layers {
    pub(crate) fn new(
        options: bool,
        requested: bool,
        snapshot: Option<&stats_panel::Snapshot>,
    ) -> Self {
        Self {
            options,
            statistics: requested || snapshot.is_some(),
        }
    }

    pub(crate) fn hud_visible(self) -> bool {
        !self.options && !self.statistics
    }

    pub(crate) fn mouse(
        self,
        panel: &mut stats_panel::View,
        assets: &stats_panel::Assets,
        snapshot: Option<&stats_panel::Snapshot>,
        point: Option<[f32; 2]>,
        left_button: bool,
        pressed: bool,
    ) -> MouseRoute {
        if !self.statistics {
            return MouseRoute::City;
        }
        // Capture even outside the graph, and while its worker reply is pending.
        // Hidden primary-group widgets must never see either mouse edge.
        MouseRoute::Statistics(if left_button {
            snapshot.and_then(|snapshot| panel.pointer(assets, point, pressed, snapshot))
        } else {
            None
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statistics_captures_hidden_hud_until_ok_restores_the_city() {
        let assets = stats_panel::Assets::input_test_assets();
        let mut panel = stats_panel::View::default();
        let mut layers = Layers::new(false, false, None);
        assert!(layers.hud_visible());

        // The graph button's request hides/captures immediately, before the
        // asynchronous worker has published the graph's snapshot.
        layers = Layers::new(false, true, None);
        assert!(!layers.hud_visible());
        assert!(matches!(
            layers.mouse(&mut panel, &assets, None, Some([580., 460.]), true, true),
            MouseRoute::Statistics(None)
        ));
        let snapshot = stats_panel::Snapshot {
            state: stats_panel::State::show(0, true, 1).unwrap(),
            players: vec![stats_panel::Player {
                character: 0,
                name: b"Player".to_vec(),
            }],
            history: vec![], // Input never reads graph history or uses a GPU.
            years_per_day: 5,
        };
        layers = Layers::new(false, false, Some(&snapshot));
        assert!(!layers.hud_visible());
        // Block/detail, clock/money, miniature navigator/compass/graph/speed,
        // and comparison coordinates cannot fall through to the city handler.
        for point in [
            [20., 50.],
            [600., 20.],
            [580., 400.],
            [580., 460.],
            [20., 450.],
        ] {
            for left_button in [true, false] {
                for pressed in [true, false] {
                    assert!(matches!(
                        layers.mouse(
                            &mut panel,
                            &assets,
                            Some(&snapshot),
                            Some(point),
                            left_button,
                            pressed,
                        ),
                        MouseRoute::Statistics(None)
                    ));
                }
            }
        }
        // Exercise the real graph widget's press/release action through the
        // same routing function as Inspection::statistics_mouse.
        let mut closed = false;
        for pressed in [true, false] {
            let route = layers.mouse(
                &mut panel,
                &assets,
                Some(&snapshot),
                Some([320., 415.]),
                true,
                pressed,
            );
            match route {
                MouseRoute::Statistics(Some(stats_panel::Action::Close)) if !pressed => {
                    closed = true
                }
                MouseRoute::Statistics(None) if pressed => {}
                _ => panic!("Ok must close only on release"),
            }
            assert_eq!(panel.take_click_cue(), pressed);
            assert!(!layers.hud_visible(), "retain capture until worker closes");
        }
        assert!(closed);
        layers = Layers::new(false, false, None); // worker's closed snapshot
        assert!(layers.hud_visible());
        assert!(matches!(
            layers.mouse(&mut panel, &assets, None, Some([580., 460.]), true, true),
            MouseRoute::City
        ));
    }
}

#[cfg(test)]
mod queued_prompt_tests {
    use super::*;
    use crate::intro::{dialog_keys, process_frontend::PhysicalSample};
    use winit::keyboard::{KeyCode, PhysicalKey};

    fn request(context: u32) -> crate::prompt::Request {
        crate::prompt::Request {
            script: None,
            dialog: Some(crate::human_dialog::Dialog {
                button_count: 1,
                context,
                timeout: false,
                ..Default::default()
            }),
            title: 0,
            body: 0,
            dismissal_id: 0,
            card: None,
        }
    }

    #[test]
    fn queued_dismissal_reopens_exposed_city_mouse_route_and_retains_prompt_hit_area() {
        let mut prompts = crate::prompt::SharedState::default();
        prompts.submit(request(17));
        prompts.submit(request(29));
        let mut keys = dialog_keys::Input::default();
        keys.event1(Some(&mut prompts.lock()));
        let assets = crate::prompt::Assets::synthetic_frontend(vec![]);
        let exposed = [600., 450.];
        let occupied = [320., 290.];
        assert!(!assets.input_occupied(exposed, [0.; 2]));
        assert!(prompt_captures(&prompts, false));
        keys.physical(PhysicalSample::Key {
            key: PhysicalKey::Code(KeyCode::Enter),
            down: true,
            repeat: false,
        });
        keys.event1(Some(&mut prompts.lock()));
        assert_eq!(prompts.take_dialog_replies()[0].context, 17);
        prompts.finish_dismiss(vec![]);
        assert!(prompts.visible());
        // Both real mouse phases now fall through the live Intro admission test.
        for _down in [true, false] {
            assert!(!prompt_captures(
                &prompts,
                assets.input_occupied(exposed, [0.; 2]),
            ));
        }
        assert!(!prompts.snapshot(exposed).unwrap().state().blocks_controls());
        // The promoted prompt still owns clicks inside its area and dispatches its reply.
        for down in [true, false] {
            assert!(prompt_captures(
                &prompts,
                assets.input_occupied(occupied, [0.; 2]),
            ));
            let snapshot = prompts.snapshot(occupied).unwrap();
            prompts.dialog_mouse(snapshot.generation(), down, &assets.dialog_buttons(1));
        }
        assert_eq!(prompts.take_dialog_replies()[0].context, 29);
        prompts.finish_dismiss(vec![]);
        prompts.submit(request(41));
        assert!(
            prompt_captures(&prompts, false),
            "a new activation disables again"
        );
    }
}

#[cfg(test)]
mod card_input_tests {
    use crate::card_panel::{Assets, Entry, Input, Panel};
    use openmt2001::session::cards::Action;

    #[test]
    fn shown_card_icon_admits_a_new_open_after_target_selection_changes() {
        let mut assets = Assets::routing_test_fixture();
        assets.entry = [570., 10., 590., 30.];
        assets.buttons =
            std::array::from_fn(|i| [20. + 40. * i as f32, 400., 50. + 40. * i as f32, 420.]);
        // The panel is still the presentation from before a target was selected.
        let panel = Panel {
            card: 0,
            body: 0,
            amount: None,
            buttons: [false, false, true, true],
        };
        let entry = Entry {
            enabled: true,
            mode: 2,
            target: true,
        };
        let point = Some([580., 20.]);
        let mut input = Input::default();
        assert_eq!(
            Input::click_target(&assets, Some(panel), entry, point),
            Some(4)
        );
        assert!(
            input
                .mouse(&assets, Some(panel), entry, point, true)
                .is_none()
        );
        assert!(input.captured());
        assert!(matches!(
            input.mouse(&assets, Some(panel), entry, point, false),
            Some(Action::Open)
        ));
        assert!(!input.captured());
        // An Open request reaches the existing host's Present callback again;
        // disabled modes and release outside the icon must not issue one.
        for entry in [
            Entry {
                enabled: false,
                ..entry
            },
            Entry { mode: 0, ..entry },
        ] {
            assert!(
                input
                    .mouse(&assets, Some(panel), entry, point, true)
                    .is_none()
            );
            assert!(
                input
                    .mouse(&assets, Some(panel), entry, point, false)
                    .is_none()
            );
        }
        assert!(
            input
                .mouse(&assets, Some(panel), entry, point, true)
                .is_none()
        );
        assert!(
            input
                .mouse(&assets, Some(panel), entry, Some([500., 20.]), false)
                .is_none()
        );
        // Moving a captured card-action press onto the icon cannot turn it into Open.
        assert!(
            input
                .mouse(&assets, Some(panel), entry, Some([115., 410.]), true)
                .is_none()
        );
        assert!(
            input
                .mouse(&assets, Some(panel), entry, point, false)
                .is_none()
        );
    }
}

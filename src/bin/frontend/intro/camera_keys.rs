//! Foreground view shortcuts. Numeric camera callbacks stay with their owner.
use super::process_frontend::PhysicalSample;
use winit::keyboard::{KeyCode, PhysicalKey};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    CityView,
    ParentBlock,
    FreeCamera,
    NextResident,
}

#[derive(Default, Clone, Copy)]
pub(super) struct Gates {
    pub active: bool,
    pub modal: bool,
    pub tutorial: bool,
    pub text_entry: bool,
    pub city_view: bool,
    pub free_camera: bool,
    pub resident_cycle: bool,
}

#[derive(Default)]
pub(super) struct Input {
    held: [bool; 4],
    left_alt: bool,
}
impl Input {
    /// 0x4ba643 samples selected-level busy and the secondary group, independently
    /// of primary planner/adjustment visibility and camera-control restrictions.
    pub(super) fn dispatch_tab(
        &mut self,
        sample: PhysicalSample,
        view: Option<&mut super::Inspection>,
        active: bool,
        busy: u8,
        suppressed: bool,
        strategic: super::CameraSample,
    ) {
        let gates = view.as_ref().map_or(Gates::default(), |view| Gates {
            active: active && !suppressed,
            modal: view.ui_graph.as_ref().map_or_else(
                || {
                    view.options_visible()
                        || view.save_visible()
                        || view.settings_visible()
                        || view.auction_visible()
                        || view.stats_requested
                        || view.result.is_some()
                        || view.result_pending.is_some()
                        || view.live_status.as_ref().is_some_and(|s| {
                            s.stats.is_some()
                                || s.market_share.is_some()
                                || s.result_request.is_some()
                        })
                },
                |graph| graph.group_enabled(super::camera_live::navigation::Group::Secondary),
            ),
            tutorial: busy != 0,
            city_view: view
                .camera_navigation
                .as_ref()
                .is_none_or(|n| n.mode() != 1),
            ..Default::default()
        });
        if self.sample(sample, gates) == Some(Action::CityView)
            && let Some(view) = view
        {
            view.toggle_navigation_camera(strategic);
        }
    }
    pub(super) fn sample(&mut self, sample: PhysicalSample, gates: Gates) -> Option<Action> {
        let (key, down, fresh) = match sample {
            PhysicalSample::Key { key, down, repeat } => (key, down, !repeat),
            // Focus reconciliation updates history without inventing a press.
            PhysicalSample::SyntheticKey { key, down } => (key, down, false),
            PhysicalSample::Unfocus => {
                *self = Self::default();
                return None;
            }
            _ => return None,
        };
        if key == PhysicalKey::Code(KeyCode::AltLeft) {
            self.left_alt = down;
            return None;
        }
        // 4ba643 uses the Tab edge and excludes DIK_LMENU (left Alt).
        let (index, action) = match key {
            PhysicalKey::Code(KeyCode::Tab) => (0, Action::CityView),
            PhysicalKey::Code(KeyCode::Home) => (1, Action::ParentBlock),
            PhysicalKey::Code(KeyCode::KeyF) => (2, Action::FreeCamera),
            // 0x4ba79b reads scan22 (G), current down / previous up.
            PhysicalKey::Code(KeyCode::KeyG) => (3, Action::NextResident),
            _ => return None,
        };
        let edge = fresh && down && !self.held[index];
        // Always retire physical history, including events swallowed by a gate.
        self.held[index] = down;
        (edge
            && gates.active
            // G's central branch ignores ordinary panel modality. Its
            // complete native admission is supplied by resident_cycle.
            && (action == Action::NextResident || !gates.modal)
            && (action == Action::NextResident || !gates.tutorial)
            // 4ba643 has no text-focus gate; Home keeps its current gate.
            && (matches!(action, Action::CityView | Action::NextResident) || !gates.text_entry)
            && (action != Action::CityView || gates.city_view && !self.left_alt)
            && (action != Action::FreeCamera || gates.free_camera && self.left_alt)
            && (action != Action::NextResident || gates.resident_cycle))
            .then_some(action)
    }
}

pub(super) fn is_tab(sample: PhysicalSample) -> bool {
    matches!(
        sample,
        PhysicalSample::Key {
            key: PhysicalKey::Code(KeyCode::Tab),
            ..
        } | PhysicalSample::SyntheticKey {
            key: PhysicalKey::Code(KeyCode::Tab),
            ..
        }
    )
}

/// The Session reads the selected level before we poll G or Tab edges. Other keys
/// continue immediately while that query is outstanding; no native graph is installed.
#[derive(Default)]
pub(super) struct ResidentInput {
    pending: std::collections::VecDeque<(PhysicalSample, Option<std::sync::mpsc::Receiver<u8>>)>,
}
impl ResidentInput {
    pub(super) fn push(
        &mut self,
        sample: PhysicalSample,
        query: Option<std::sync::mpsc::Receiver<u8>>,
    ) {
        self.pending.push_back((sample, query));
    }
    pub(super) fn clear(&mut self) {
        self.pending.clear();
    }
    pub(super) fn poll(&mut self) -> Option<(PhysicalSample, Result<u8, String>)> {
        let (_, query) = self.pending.front()?;
        let busy = if let Some(query) = query {
            match query.try_recv() {
                Ok(busy) => Ok(busy),
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Err("resident selected-level query disconnected".into())
                }
            }
        } else {
            Ok(0)
        };
        Some((self.pending.pop_front().unwrap().0, busy))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(code: KeyCode, down: bool, repeat: bool) -> PhysicalSample {
        PhysicalSample::Key {
            key: PhysicalKey::Code(code),
            down,
            repeat,
        }
    }
    fn open() -> Gates {
        Gates {
            active: true,
            city_view: true,
            resident_cycle: true,
            ..Gates::default()
        }
    }
    #[test]
    fn original_view_keys_map_once_per_press() {
        let mut input = Input::default();
        for (code, action) in [
            (KeyCode::Tab, Action::CityView),
            (KeyCode::Home, Action::ParentBlock),
            (KeyCode::KeyG, Action::NextResident),
        ] {
            assert_eq!(input.sample(key(code, true, false), open()), Some(action));
            assert_eq!(input.sample(key(code, true, true), open()), None);
            assert_eq!(input.sample(key(code, true, false), open()), None);
            assert_eq!(input.sample(key(code, false, false), open()), None);
            assert_eq!(input.sample(key(code, true, false), open()), Some(action));
            input.sample(key(code, false, false), open());
        }
    }
    #[test]
    fn gates_consume_presses_without_replaying_after_dismissal() {
        for gate in [
            Gates {
                active: false,
                ..open()
            },
            Gates {
                modal: true,
                ..open()
            },
            Gates {
                tutorial: true,
                ..open()
            },
        ] {
            for code in [KeyCode::Tab, KeyCode::Home] {
                let mut input = Input::default();
                assert_eq!(input.sample(key(code, true, false), gate), None);
                assert_eq!(input.sample(key(code, true, true), open()), None);
                assert_eq!(input.sample(key(code, true, false), open()), None);
                input.sample(key(code, false, false), gate);
                assert!(input.sample(key(code, true, false), open()).is_some());
            }
        }
    }
    #[test]
    fn tab_toggles_city_view_during_chat_without_editing_its_state() {
        let mut chat = crate::chat_panel::Panel::default();
        chat.text("abc", |_| Ok(0));
        chat.open = true;
        let gates = Gates {
            text_entry: chat.open,
            ..open()
        };
        let mut input = Input::default();
        assert_eq!(
            input.sample(key(KeyCode::Tab, true, false), gates),
            Some(Action::CityView)
        );
        assert_eq!(input.sample(key(KeyCode::Tab, true, true), gates), None);
        assert!(chat.open);
        assert_eq!(chat.input, b"abc");
        assert_eq!(input.sample(key(KeyCode::Home, true, false), gates), None);
        assert_eq!(input.sample(key(KeyCode::Home, true, false), open()), None);
        input.sample(key(KeyCode::Home, false, false), gates);
        assert_eq!(
            input.sample(key(KeyCode::Home, true, false), open()),
            Some(Action::ParentBlock)
        );
    }
    #[test]
    fn resident_cycle_uses_its_own_admission_with_an_ordinary_panel_open() {
        // Planner/Adjustment set the shared camera modal gate. The central
        // resident branch has its own mode/chat/busy/input gate (0x4ba79b).
        let gates = Gates {
            modal: true,
            ..open()
        };
        let mut input = Input::default();
        assert_eq!(
            input.sample(key(KeyCode::KeyG, true, false), gates),
            Some(Action::NextResident)
        );
        assert_eq!(input.sample(key(KeyCode::KeyG, true, true), gates), None);
        assert_eq!(input.sample(key(KeyCode::KeyG, true, false), gates), None);
        input.sample(key(KeyCode::KeyG, false, false), gates);
        assert_eq!(
            input.sample(key(KeyCode::KeyG, true, false), gates),
            Some(Action::NextResident)
        );
        for code in [KeyCode::Tab, KeyCode::Home, KeyCode::KeyF] {
            assert_eq!(input.sample(key(code, true, false), gates), None);
        }
    }
    #[test]
    fn resident_cycle_retires_blocked_presses() {
        for gate in [
            Gates {
                active: false,
                ..open()
            },
            Gates {
                resident_cycle: false,
                ..open()
            },
        ] {
            let mut input = Input::default();
            assert_eq!(input.sample(key(KeyCode::KeyG, true, false), gate), None);
            assert_eq!(input.sample(key(KeyCode::KeyG, true, true), open()), None);
            assert_eq!(input.sample(key(KeyCode::KeyG, true, false), open()), None);
            input.sample(key(KeyCode::KeyG, false, false), open());
            assert_eq!(
                input.sample(key(KeyCode::KeyG, true, false), open()),
                Some(Action::NextResident)
            );
        }
    }
    #[test]
    fn alt_tab_and_disabled_city_view_do_not_toggle() {
        {
            let alt = KeyCode::AltLeft;
            let mut input = Input::default();
            input.sample(key(alt, true, false), open());
            assert_eq!(input.sample(key(KeyCode::Tab, true, false), open()), None);
            input.sample(key(alt, false, false), open());
            assert_eq!(input.sample(key(KeyCode::Tab, true, true), open()), None);
            input.sample(key(KeyCode::Tab, false, false), open());
            assert_eq!(
                input.sample(key(KeyCode::Tab, true, false), open()),
                Some(Action::CityView)
            );
        }
        assert_eq!(
            Input::default().sample(
                key(KeyCode::Tab, true, false),
                Gates {
                    city_view: false,
                    ..open()
                }
            ),
            None
        );
    }
    #[test]
    fn focus_reconciliation_never_fabricates_a_view_action() {
        for code in [KeyCode::Tab, KeyCode::Home, KeyCode::KeyG] {
            let mut input = Input::default();
            input.sample(key(code, true, false), open());
            input.sample(PhysicalSample::Unfocus, open());
            assert_eq!(
                input.sample(
                    PhysicalSample::SyntheticKey {
                        key: PhysicalKey::Code(code),
                        down: true
                    },
                    open()
                ),
                None
            );
            assert_eq!(input.sample(key(code, true, true), open()), None);
            input.sample(key(code, false, false), open());
            assert!(input.sample(key(code, true, false), open()).is_some());
        }
    }
}

#[cfg(test)]
mod flight_tests {
    use super::*;
    fn key(code: KeyCode, down: bool) -> PhysicalSample {
        PhysicalSample::Key {
            key: PhysicalKey::Code(code),
            down,
            repeat: false,
        }
    }
    fn open() -> Gates {
        Gates {
            active: true,
            free_camera: true,
            ..Default::default()
        }
    }
    #[test]
    fn flight_requires_left_alt_and_f_edge_and_retires_blocked_presses() {
        let mut i = Input::default();
        i.sample(key(KeyCode::AltRight, true), open());
        assert_eq!(i.sample(key(KeyCode::KeyF, true), open()), None);
        i.sample(key(KeyCode::KeyF, false), open());
        i.sample(key(KeyCode::AltLeft, true), open());
        assert_eq!(
            i.sample(key(KeyCode::KeyF, true), open()),
            Some(Action::FreeCamera)
        );
        assert_eq!(i.sample(key(KeyCode::KeyF, true), open()), None);
        for gate in [
            Gates {
                active: false,
                ..open()
            },
            Gates {
                modal: true,
                ..open()
            },
            Gates {
                tutorial: true,
                ..open()
            },
            Gates {
                text_entry: true,
                ..open()
            },
            Gates {
                free_camera: false,
                ..open()
            },
        ] {
            i.sample(key(KeyCode::KeyF, false), open());
            assert_eq!(i.sample(key(KeyCode::KeyF, true), gate), None);
            assert_eq!(i.sample(key(KeyCode::KeyF, true), open()), None);
        }
        i.sample(PhysicalSample::Unfocus, open());
        assert_eq!(i.sample(key(KeyCode::KeyF, true), open()), None);
    }
}

#[cfg(test)]
mod resident_gate_tests {
    use super::*;
    fn key(down: bool, repeat: bool) -> PhysicalSample {
        PhysicalSample::Key {
            key: PhysicalKey::Code(KeyCode::KeyG),
            down,
            repeat,
        }
    }
    #[test]
    fn resident_query_precedes_edge_poll_and_preserves_releases() {
        let mut pending = ResidentInput::default();
        let mut input = Input::default();
        let (reply, query) = std::sync::mpsc::channel();
        pending.push(key(true, false), Some(query));
        pending.push(key(true, true), None);
        pending.push(key(false, false), None);
        assert!(pending.poll().is_none());
        reply.send(1).unwrap();
        for expected_busy in [1, 0, 0] {
            let (sample, busy) = pending.poll().unwrap();
            let busy = busy.unwrap();
            assert_eq!(busy, expected_busy);
            assert_eq!(
                input.sample(
                    sample,
                    Gates {
                        active: true,
                        resident_cycle: busy == 0,
                        ..Default::default()
                    }
                ),
                None
            );
        }
        // Once blocked presses and their releases retire, a new press works.
        assert_eq!(
            input.sample(
                key(true, false),
                Gates {
                    active: true,
                    resident_cycle: true,
                    // These approximate gates must not override the source G gates.
                    text_entry: true,
                    tutorial: true,
                    ..Default::default()
                }
            ),
            Some(Action::NextResident)
        );
    }
    #[test]
    fn resident_query_disconnect_and_cancel_never_replay_input() {
        let mut pending = ResidentInput::default();
        let (reply, query) = std::sync::mpsc::channel();
        pending.push(key(true, false), Some(query));
        drop(reply);
        assert!(pending.poll().unwrap().1.is_err());
        assert!(pending.poll().is_none());
        let (_reply, query) = std::sync::mpsc::channel();
        pending.push(key(true, false), Some(query));
        pending.push(key(false, false), None);
        pending.clear();
        assert!(pending.poll().is_none());
    }
}

#[cfg(test)]
#[path = "city_tab_tests.rs"]
mod city_tab_tests;

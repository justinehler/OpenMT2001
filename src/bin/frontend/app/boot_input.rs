//! Boot-stage admission shared by decoded-media completion and keyboard input.
use winit::{event::MouseButton, keyboard::NamedKey};

pub(super) enum Event {
    Key(NamedKey),
    Completed,
}

pub(super) fn next(stage: usize, event: Event) -> usize {
    match event {
        Event::Completed => stage.saturating_add(1).min(3),
        Event::Key(key) => {
            let _ = key;
            stage
        }
    }
}

/// Where a pressed (non-repeating) named key goes in the boot sequence.
/// There is deliberately no variant that leaves the program: a key can only
/// skip or be ignored. The original polls its keyboard and mouse only once its
/// main loop runs (0x4ba580), so nothing before the 3D intro reacts to a tap.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum KeyRoute {
    /// Boot movie and notices: the keyboard cannot complete them.
    Advance,
    /// The intro exists: it decides (Escape/Space/Enter open the menu).
    IntroSkip,
    /// The intro is still loading: a tap does nothing. Only a key or button
    /// still held when the intro appears skips it (see `HeldSkipInputs`).
    Ignore,
}

pub(super) fn route_key(stage: usize, intro_ready: bool, _key: NamedKey) -> KeyRoute {
    match (stage, intro_ready) {
        (3, true) => KeyRoute::IntroSkip,
        (3, false) => KeyRoute::Ignore,
        _ => KeyRoute::Advance,
    }
}

/// The skip keys and mouse buttons currently held while the intro is not
/// there yet. The original samples its input devices (as states, not as taps)
/// when the 3D intro starts and skips it to the menu if any of them is down.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct HeldSkipInputs {
    keys: [bool; 3],
    buttons: [bool; 2],
}

impl HeldSkipInputs {
    pub(super) fn key(&mut self, key: NamedKey, down: bool) {
        let slot = match key {
            NamedKey::Escape => 0,
            NamedKey::Space => 1,
            NamedKey::Enter => 2,
            _ => return,
        };
        self.keys[slot] = down;
    }

    pub(super) fn button(&mut self, button: MouseButton, down: bool) {
        match button {
            MouseButton::Left => self.buttons[0] = down,
            MouseButton::Right => self.buttons[1] = down,
            _ => (),
        }
    }

    /// Releases seen while the window is unfocused never arrive.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn any(&self) -> bool {
        self.keys.iter().chain(&self.buttons).any(|down| *down)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKIP_KEYS: [NamedKey; 3] = [NamedKey::Escape, NamedKey::Space, NamedKey::Enter];

    #[test]
    fn every_boot_stage_ignores_a_key_tap_and_nothing_leaves_the_program() {
        // Publisher movie (0), studio splash (1), legal notice (2): the
        // original runs these in one blocking call with no input handling.
        for stage in 0..3 {
            for key in SKIP_KEYS {
                assert_eq!(route_key(stage, false, key), KeyRoute::Advance);
                assert_eq!(next(stage, Event::Key(key)), stage, "stage {stage}");
            }
        }
        // 3D intro loading (3, not ready): the original does not poll yet.
        for key in SKIP_KEYS.into_iter().chain([NamedKey::ArrowDown]) {
            assert_eq!(route_key(3, false, key), KeyRoute::Ignore);
            assert_eq!(next(3, Event::Key(key)), 3);
        }
        // 3D intro playing (3, ready): Escape, Space and Enter skip it.
        for key in SKIP_KEYS {
            assert_eq!(route_key(3, true, key), KeyRoute::IntroSkip);
        }
    }

    #[test]
    fn a_tap_before_the_intro_exists_is_forgotten_but_a_held_input_skips() {
        let mut held = HeldSkipInputs::default();
        for key in SKIP_KEYS {
            held.key(key, true);
            held.key(key, false);
        }
        for button in [MouseButton::Left, MouseButton::Right] {
            held.button(button, true);
            held.button(button, false);
        }
        assert!(!held.any(), "press and release before the intro: no skip");

        for key in SKIP_KEYS {
            held.key(key, true);
            assert!(held.any(), "{key:?} still down when the intro appears");
            held.key(key, false);
            assert!(!held.any());
        }
        for button in [MouseButton::Left, MouseButton::Right] {
            held.button(button, true);
            assert!(held.any(), "{button:?} still down when the intro appears");
            held.button(button, false);
            assert!(!held.any());
        }
    }

    #[test]
    fn other_keys_and_buttons_never_skip_and_focus_loss_forgets_held_inputs() {
        let mut held = HeldSkipInputs::default();
        held.key(NamedKey::ArrowDown, true);
        held.key(NamedKey::Tab, true);
        held.button(MouseButton::Middle, true);
        assert!(!held.any());
        held.key(NamedKey::Escape, true);
        held.button(MouseButton::Left, true);
        held.clear();
        assert!(
            !held.any(),
            "a release the window never saw is not remembered"
        );
    }

    #[test]
    fn boot_movie_waits_for_playback_completion_despite_keyboard_input() {
        let mut stage = 0;
        for key in [
            NamedKey::Escape,
            NamedKey::Space,
            NamedKey::Enter,
            NamedKey::ArrowDown,
        ] {
            stage = next(stage, Event::Key(key));
            assert_eq!(
                stage, 0,
                "keyboard input cannot complete the synchronous movie"
            );
        }
        stage = next(stage, Event::Completed);
        assert_eq!(stage, 1);
        for expected in [2, 3, 3] {
            assert_eq!(next(stage, Event::Key(NamedKey::Enter)), stage);
            stage = next(stage, Event::Completed);
            assert_eq!(stage, expected);
        }
    }
}

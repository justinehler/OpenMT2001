//! Boot-stage admission shared by decoded-media completion, keyboard and
//! mouse input.
use winit::{event::MouseButton, keyboard::NamedKey};

/// The last boot stage: the 3D intro and the menu. Stages 0..3 are the
/// publisher movie (0), the studio logo (1) and the legal notice (2).
const INTRO_STAGE: usize = 3;
const NOTICE_STAGE: usize = 2;

pub(super) enum Event {
    Key(NamedKey),
    /// A left-button press.
    Click,
    Completed,
}

/// The keys that skip: the same three that skip the 3D intro.
fn is_skip_key(key: NamedKey) -> bool {
    matches!(key, NamedKey::Escape | NamedKey::Space | NamedKey::Enter)
}

/// Escape, Space, Enter or a click go straight past the movie and both logo
/// screens to the 3D intro, from any of them, with no lockout. The original
/// plays these three in one blocking call; this is a deliberate engine
/// convenience, and the saved Skip Startup Logos setting does the same at
/// launch.
pub(super) fn next(stage: usize, event: Event) -> usize {
    match event {
        Event::Completed => stage.saturating_add(1).min(INTRO_STAGE),
        Event::Key(key) if stage < INTRO_STAGE && is_skip_key(key) => INTRO_STAGE,
        Event::Click if stage < INTRO_STAGE => INTRO_STAGE,
        Event::Key(_) | Event::Click => stage,
    }
}

/// The original shows the legal notice only when the game runs in the
/// language `usa`; in every other language the studio logo is followed at
/// once by the loading picture. `stage` is where the boot would go next.
pub(super) fn skip_absent_notice(stage: usize, has_notice: bool) -> usize {
    if stage == NOTICE_STAGE && !has_notice {
        INTRO_STAGE
    } else {
        stage
    }
}

/// Where a pressed (non-repeating) named key goes in the boot sequence.
/// There is deliberately no variant that leaves the program: a key can only
/// skip or be ignored.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum KeyRoute {
    /// Movie and notices: Escape, Space and Enter skip them to the 3D intro.
    Advance,
    /// The intro exists: it decides (Escape/Space/Enter open the menu).
    IntroSkip,
    /// Nothing to do: any other key, or a tap while the intro still loads.
    /// Only a key or button still held when the intro appears skips it (see
    /// `HeldSkipInputs`).
    Ignore,
}

pub(super) fn route_key(stage: usize, intro_ready: bool, key: NamedKey) -> KeyRoute {
    match (stage, intro_ready) {
        (INTRO_STAGE, true) => KeyRoute::IntroSkip,
        (INTRO_STAGE, false) => KeyRoute::Ignore,
        _ if is_skip_key(key) => KeyRoute::Advance,
        _ => KeyRoute::Ignore,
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
    const OTHER_KEYS: [NamedKey; 4] = [
        NamedKey::ArrowDown,
        NamedKey::Tab,
        NamedKey::Backspace,
        NamedKey::F1,
    ];

    #[test]
    fn escape_space_enter_and_click_skip_every_splash_stage_to_the_intro() {
        // Publisher movie (0), studio logo (1), legal notice (2): each ends at
        // once, straight at the 3D intro, with no stage left to wait through.
        for stage in 0..INTRO_STAGE {
            for key in SKIP_KEYS {
                assert_eq!(route_key(stage, false, key), KeyRoute::Advance);
                assert_eq!(
                    next(stage, Event::Key(key)),
                    INTRO_STAGE,
                    "{key:?} at {stage}"
                );
            }
            assert_eq!(next(stage, Event::Click), INTRO_STAGE, "click at {stage}");
        }
    }

    #[test]
    fn other_keys_do_not_skip_and_nothing_leaves_the_program() {
        for stage in 0..INTRO_STAGE {
            for key in OTHER_KEYS {
                assert_eq!(route_key(stage, false, key), KeyRoute::Ignore);
                assert_eq!(next(stage, Event::Key(key)), stage, "{key:?} at {stage}");
            }
        }
        // 3D intro loading (3, not ready): a tap is forgotten, as in the original.
        for key in SKIP_KEYS.into_iter().chain(OTHER_KEYS) {
            assert_eq!(route_key(INTRO_STAGE, false, key), KeyRoute::Ignore);
            assert_eq!(next(INTRO_STAGE, Event::Key(key)), INTRO_STAGE);
        }
        assert_eq!(next(INTRO_STAGE, Event::Click), INTRO_STAGE);
        // 3D intro playing (3, ready): Escape, Space and Enter skip it.
        for key in SKIP_KEYS {
            assert_eq!(route_key(INTRO_STAGE, true, key), KeyRoute::IntroSkip);
        }
    }

    #[test]
    fn a_skip_has_no_lockout_and_media_completion_still_advances_one_stage() {
        // Every skip works on the very first event, at every stage, and again
        // right after the previous stage ended by itself.
        let mut stage = 0;
        stage = next(stage, Event::Completed);
        assert_eq!(stage, 1);
        assert_eq!(next(stage, Event::Key(NamedKey::Space)), INTRO_STAGE);
        stage = next(stage, Event::Completed);
        assert_eq!(stage, 2);
        assert_eq!(next(stage, Event::Click), INTRO_STAGE);
        stage = next(stage, Event::Completed);
        assert_eq!(stage, INTRO_STAGE);
        assert_eq!(next(stage, Event::Completed), INTRO_STAGE);
        // Pressing again at the intro stage never walks backwards.
        for key in SKIP_KEYS {
            assert_eq!(next(INTRO_STAGE, Event::Key(key)), INTRO_STAGE);
        }
    }

    #[test]
    fn a_language_without_the_legal_notice_goes_from_the_logo_to_loading() {
        // `usa` keeps all four stages.
        assert_eq!(
            skip_absent_notice(next(1, Event::Completed), true),
            NOTICE_STAGE
        );
        // Every other language: the movie, the logo, then loading.
        assert_eq!(skip_absent_notice(next(0, Event::Completed), false), 1);
        assert_eq!(
            skip_absent_notice(next(1, Event::Completed), false),
            INTRO_STAGE
        );
        assert_eq!(
            skip_absent_notice(next(0, Event::Click), false),
            INTRO_STAGE
        );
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
}

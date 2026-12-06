//! Boot-stage admission shared by decoded-media completion and keyboard input.
use winit::keyboard::NamedKey;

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
/// skip, wait or be ignored.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum KeyRoute {
    /// Boot movies and notices: the keyboard cannot complete them.
    Advance,
    /// The intro exists: it decides (Escape/Space/Enter open the menu).
    IntroSkip,
    /// The intro is still loading: open the menu as soon as it is ready.
    MenuWhenLoaded,
    Ignore,
}

pub(super) fn route_key(stage: usize, intro_ready: bool, key: NamedKey) -> KeyRoute {
    match (stage, intro_ready) {
        (3, true) => KeyRoute::IntroSkip,
        (3, false) if crate::intro::is_opening_skip_key(key) => KeyRoute::MenuWhenLoaded,
        (3, false) => KeyRoute::Ignore,
        _ => KeyRoute::Advance,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_keys_while_the_intro_loads_wait_for_the_menu_and_never_leave() {
        for key in [NamedKey::Escape, NamedKey::Space, NamedKey::Enter] {
            assert_eq!(route_key(3, false, key), KeyRoute::MenuWhenLoaded);
            assert_eq!(route_key(3, true, key), KeyRoute::IntroSkip);
        }
        assert_eq!(route_key(3, false, NamedKey::ArrowDown), KeyRoute::Ignore);
        for stage in 0..3 {
            assert_eq!(route_key(stage, false, NamedKey::Escape), KeyRoute::Advance);
        }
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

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

#[cfg(test)]
mod tests {
    use super::*;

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

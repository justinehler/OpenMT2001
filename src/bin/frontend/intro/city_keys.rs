//! New-press filtering for the city's logical key shortcuts.
//!
//! The original reads DirectInput scan state at its 50 Hz input poll and acts
//! on a rising edge: down now, up in the previous poll (0x4e51c0). A held key
//! therefore acts once, and Windows key auto-repeat never reaches these checks.
//! Escape (scan 0x01) is one of those edge tests (0x4ba6bc). Window key events
//! also carry OS auto-repeat and focus-reconciliation presses, so they are
//! filtered here before the city shortcuts see them.
use winit::keyboard::NamedKey;

/// Physical key history for rising-edge city shortcuts (Escape, F5, F9).
#[derive(Default)]
pub(super) struct Input {
    escape_held: bool,
    f5_held: bool,
    f9_held: bool,
}
impl Input {
    /// Whether this key event should reach the city shortcuts. Releases always
    /// pass so held state can retire. An Escape/F5/F9 press passes only when it
    /// is a new physical press: not an OS repeat, not a synthetic focus-gain
    /// press, and not a second down without an up in between.
    pub(super) fn admit(
        &mut self,
        key: NamedKey,
        pressed: bool,
        repeat: bool,
        synthetic: bool,
    ) -> bool {
        let held = match key {
            NamedKey::Escape => &mut self.escape_held,
            NamedKey::F5 => &mut self.f5_held,
            NamedKey::F9 => &mut self.f9_held,
            _ => return true,
        };
        let edge = pressed && !repeat && !synthetic && !*held;
        if !repeat {
            *held = pressed;
        }
        !pressed || edge
    }
    /// The window lost focus. A key released elsewhere sends no up event, so
    /// forget it rather than ignore the next real press.
    pub(super) fn unfocus(&mut self) {
        self.escape_held = false;
        self.f5_held = false;
        self.f9_held = false;
    }
}

/// No key acts on In-Game Options or its Settings page. Showing Options
/// (0x49e860) saves the frame mode and switches it to 4 (0x49e8b6), and the
/// central Escape test skips the menu dispatcher 0x491720 in mode 4
/// (0x4ba6e9). Options also holds pause reason 0, which sets 0x8b22d8. The
/// original has no Return binding for the panel either: the only readers of
/// main Return (scan 0x1c) are the generic prompt 0x42a1f0, the debug console
/// 0x434bc0 and the sequence skip 0x4b1980, and keypad Enter (scan 0x9c) is
/// read only by the sequence skip. Options closes through its buttons.
/// Where an admitted key press goes while In-Game Options or a generic
/// prompt is shown in a live city.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ModalKey {
    /// In-Game Options is shown: it swallows the key and does nothing.
    Options,
    /// Escape opens In-Game Options over the prompt.
    OpenOptions,
    /// The prompt keeps the key; its Return and Backspace are read from the
    /// physical key history instead.
    Consumed,
    /// Neither is shown: the city's other key handlers run.
    Pass,
}

/// Whether Escape may call the menu dispatcher 0x491720. The central
/// callback's Escape test (0x4ba6bc..0x4ba6f8) reads only the new press of
/// scan 0x01, the pause latch byte 0x8b22d8 and UI mode 4. Nothing in that
/// test or in 0x491720 looks at the prompt queue, so a portrait prompt, a
/// choice prompt and a card notice all let Escape through. A held pause
/// reason (F1/P, a script's Game.Pause, Options itself) sets 0x8b22d8 and
/// stops it.
pub(super) fn escape_opens_options(pause_active: bool) -> bool {
    !pause_active
}

/// The city panel shown when a new Escape press gets past In-Game Options
/// and the prompt queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EscapePanel {
    /// No panel that touches Escape.
    None,
    /// The player chat panel (0x41a920). Opening it only clears the world
    /// selection byte 0x920888, and its text field 0x443aa0 ignores
    /// character 0x1b.
    Chat,
    /// The construction panel, or a construction request still waiting for
    /// its quote. Neither changes the UI mode or holds a pause reason.
    Planning,
    /// The Business Adjustment panel (0x40c890). It changes neither.
    Adjustment,
    /// An active resident inspection keeps its selection and follow camera.
    Resident,
    /// The Save Game page (0x889020) or one of its pop-ups: Save As
    /// (0x88bc24), Overwrite or Delete (0x88c0d4).
    SavePage,
}

/// What a new Escape press does in a live city. Only three places read
/// scan 0x01: the central check (0x4ba6bc), the camera sequence skip
/// (0x4b1990) and the editor keyboard (0x4c9cc8), and no panel has an
/// Escape branch of its own.
///
/// Chat, construction planning and Business Adjustment leave the UI mode
/// alone, so Escape reaches 0x491720 there. With In-Game Options hidden,
/// 0x491720 presents Options (0x86d6a8) and leaves the panel open under
/// it. On the Save page, Options' show (0x49e860) has set UI mode 4. Its
/// Save button (0x49e970) hides Options without restoring the mode, and
/// the Save page and its pop-ups never change it, so the central check
/// skips 0x491720 and Escape does nothing.
pub(super) fn city_escape(panel: EscapePanel, pause_active: bool) -> bool {
    panel != EscapePanel::SavePage && escape_opens_options(pause_active)
}

/// Route a key press past an open Options panel, then past a prompt that
/// holds the controls. Options is checked first: once it is open over a
/// prompt, the prompt underneath gets no keys until Continue.
pub(super) fn modal_key(
    key: NamedKey,
    options_open: bool,
    prompt_open: bool,
    pause_active: bool,
) -> ModalKey {
    if options_open {
        return ModalKey::Options;
    }
    if !prompt_open {
        return ModalKey::Pass;
    }
    if key == NamedKey::Escape && escape_opens_options(pause_active) {
        ModalKey::OpenOptions
    } else {
        ModalKey::Consumed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_opens_options_over_a_prompt_once_per_press() {
        let mut input = Input::default();
        let mut options_open = false;
        let mut opened = 0;
        let escape = NamedKey::Escape;
        // A held Escape over a prompt, then its release.
        for (pressed, repeat) in [(true, false), (true, true), (true, false), (false, false)] {
            if !input.admit(escape, pressed, repeat, false) || !pressed {
                continue;
            }
            match modal_key(escape, options_open, true, false) {
                ModalKey::OpenOptions => {
                    options_open = true;
                    opened += 1;
                }
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(opened, 1, "a held Escape opens Options once");
        // With Options open over the prompt, Options owns every key, and the
        // prompt's own Return never reaches it.
        // Options' UI mode 4 also keeps Escape from 0x491720 (#632).
        for key in [NamedKey::Enter, NamedKey::Backspace, escape] {
            assert_eq!(modal_key(key, true, true, true), ModalKey::Options);
        }
    }

    #[test]
    fn a_held_pause_reason_stops_escape_but_not_the_prompt_keys() {
        // 0x8b22d8 set: Escape over a prompt does nothing.
        assert_eq!(
            modal_key(NamedKey::Escape, false, true, true),
            ModalKey::Consumed
        );
        assert!(!escape_opens_options(true));
        assert!(escape_opens_options(false));
        // Other keys stay with the prompt whatever the pause state.
        for pause_active in [false, true] {
            for key in [NamedKey::Enter, NamedKey::ArrowLeft, NamedKey::Tab] {
                assert_eq!(
                    modal_key(key, false, true, pause_active),
                    ModalKey::Consumed
                );
            }
        }
        // Without a prompt or Options the city's own handlers run.
        assert_eq!(
            modal_key(NamedKey::Escape, false, false, false),
            ModalKey::Pass
        );
    }

    #[test]
    fn session_save_result_pause_blocks_escape_before_the_ending() {
        let mut pause = openmt2001::pause::State::default();
        // 48b560 takes reason0 before its 48b490 ending callback can run.
        pause.pause(0, |_, _| Ok(())).unwrap();
        assert_eq!(pause.bytes[8], 1);
        assert_eq!(
            modal_key(NamedKey::Escape, false, true, pause.bytes[8] != 0),
            ModalKey::Consumed
        );
        assert!(!city_escape(EscapePanel::None, pause.bytes[8] != 0));
    }

    #[test]
    fn escape_over_chat_planning_and_adjustment_opens_options() {
        for panel in [
            EscapePanel::None,
            EscapePanel::Chat,
            EscapePanel::Planning,
            EscapePanel::Adjustment,
        ] {
            assert!(
                city_escape(panel, false),
                "{panel:?}: 0x491720 opens Options"
            );
            assert!(
                !city_escape(panel, true),
                "{panel:?}: 0x8b22d8 stops Escape"
            );
        }
    }

    #[test]
    fn escape_on_the_save_page_does_nothing() {
        // UI mode 4 from Options' show stays set under the Save page and its
        // pop-ups, so 0x4ba6e9 skips 0x491720 whatever the pause state.
        for pause_active in [false, true] {
            assert!(!city_escape(EscapePanel::SavePage, pause_active));
        }
    }

    #[test]
    fn escape_and_return_do_nothing_while_options_is_open() {
        // 0x49e860 sets frame mode 4, so 0x4ba6e9 never reaches 0x491720 and
        // Options (or its Settings page) stays up. It has no Return binding.
        for key in [NamedKey::Escape, NamedKey::Enter] {
            for prompt_open in [false, true] {
                for pause_active in [false, true] {
                    assert_eq!(
                        modal_key(key, true, prompt_open, pause_active),
                        ModalKey::Options
                    );
                }
            }
        }
    }

    #[test]
    fn focus_presses_do_not_act_and_unfocus_forgets_a_held_escape() {
        let mut input = Input::default();
        // Focus gain while Escape is held reports a synthetic press.
        assert!(!input.admit(NamedKey::Escape, true, false, true));
        assert!(!input.admit(NamedKey::Escape, true, true, false));
        assert!(input.admit(NamedKey::Escape, false, false, false));
        assert!(input.admit(NamedKey::Escape, true, false, false));
        // Released while another window had focus: no up event arrives.
        input.unfocus();
        assert!(input.admit(NamedKey::Escape, true, false, false));
    }

    #[test]
    fn other_keys_pass_unchanged() {
        let mut input = Input::default();
        for key in [NamedKey::ArrowLeft, NamedKey::Enter, NamedKey::PageUp] {
            assert!(input.admit(key, true, false, false));
            assert!(input.admit(key, true, true, false));
            assert!(input.admit(key, false, false, false));
        }
    }

    #[test]
    fn f5_and_f9_act_once_per_physical_press_and_reset_on_unfocus() {
        let mut input = Input::default();
        for key in [NamedKey::F5, NamedKey::F9] {
            assert!(!input.admit(key, true, false, true), "ignore synthetic");
            assert!(input.admit(key, false, false, false), "release retires");
            assert!(input.admit(key, true, false, false), "first press acts");
            assert!(!input.admit(key, true, true, false), "repeat ignored");
            assert!(!input.admit(key, true, false, false), "held ignored");
            input.unfocus();
            assert!(input.admit(key, true, false, false), "unfocus resets held");
        }
    }
}

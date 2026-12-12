//! Pure desktop windowing, focus, HiDPI and frame-pacing decisions for `App`.
use std::time::{Duration, Instant};
use winit::{
    event::{ElementState, WindowEvent},
    event_loop::ControlFlow,
    keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey},
};

/// Whether a window event triggers the live borderless-fullscreen toggle.
pub(super) fn is_fullscreen_toggle(event: &WindowEvent, modifiers: ModifiersState) -> bool {
    let WindowEvent::KeyboardInput {
        event,
        is_synthetic,
        ..
    } = event
    else {
        return false;
    };
    is_fullscreen_key(
        event.physical_key,
        &event.logical_key,
        event.state,
        event.repeat,
        *is_synthetic,
        modifiers,
    )
}

pub(super) fn is_fullscreen_key(
    physical_key: PhysicalKey,
    logical_key: &Key,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
    modifiers: ModifiersState,
) -> bool {
    if state != ElementState::Pressed || repeat || is_synthetic {
        return false;
    }
    let is_f11 = matches!(physical_key, PhysicalKey::Code(KeyCode::F11))
        || matches!(logical_key, Key::Named(NamedKey::F11));
    if is_f11 && modifiers.is_empty() {
        return true;
    }
    let is_enter = matches!(
        physical_key,
        PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter)
    ) || matches!(logical_key, Key::Named(NamedKey::Enter));
    is_enter
        && modifiers.alt_key()
        && !modifiers.control_key()
        && !modifiers.super_key()
        && !modifiers.shift_key()
}

/// Keeps only finite, strictly positive DPI scale factors.
pub(super) fn valid_scale_factor(scale: f64) -> Option<f64> {
    (scale.is_finite() && scale > 0.0).then_some(scale)
}

/// Rescales the cached physical cursor pointer across a DPI scale change so
/// pointer-driven hover stays aligned until the next OS `CursorMoved` arrives.
pub(super) fn rescale_cursor_pointer(
    pointer: Option<[f64; 2]>,
    old_scale: f64,
    new_scale: f64,
) -> Option<[f64; 2]> {
    let [x, y] = pointer?;
    let (Some(old), Some(new)) = (valid_scale_factor(old_scale), valid_scale_factor(new_scale))
    else {
        return Some([x, y]);
    };
    let ratio = new / old;
    if !ratio.is_finite() {
        return Some([x, y]);
    }
    Some([x * ratio, y * ratio])
}

/// Boot-movie audio volume for the current focus state and engine audio mixer:
/// muted while unfocused or when the player mutes audio, scaled by `master_volume`.
pub(super) fn movie_audio_volume(
    focused: Option<bool>,
    mixer: crate::audio_bus::AudioMixer,
) -> f32 {
    if focused == Some(false) {
        0.0
    } else {
        mixer.master_gain()
    }
}

/// Event-loop redraw and sleep decision for `App::about_to_wait_inner`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FramePacing {
    pub(super) request_redraw: bool,
    pub(super) control_flow: ControlFlow,
    pub(super) next_redraw: Instant,
}

/// Chooses display-paced polling (`Vsync`) / uncapped polling (`Unlimited`) /
/// monotonic frame-interval pacing (`Cap60`, `Cap120`) while the 3D frontend is
/// visible, and bounded frame-interval waits during boot or while minimized/occluded.
pub(super) fn frame_pacing(
    intro_ready: bool,
    presenter_idle: bool,
    now: Instant,
    next_redraw: Instant,
    interval: Duration,
    fps_cap: crate::render_settings::FpsCap,
) -> FramePacing {
    if intro_ready && !presenter_idle {
        if let Some(cap_interval) = fps_cap.frame_interval() {
            return if now >= next_redraw {
                let stepped = next_redraw + cap_interval;
                let deadline = if stepped > now {
                    stepped
                } else {
                    now + cap_interval
                };
                FramePacing {
                    request_redraw: true,
                    control_flow: ControlFlow::WaitUntil(deadline),
                    next_redraw: deadline,
                }
            } else {
                FramePacing {
                    request_redraw: false,
                    control_flow: ControlFlow::WaitUntil(next_redraw),
                    next_redraw,
                }
            };
        }
        return FramePacing {
            request_redraw: true,
            control_flow: ControlFlow::Poll,
            next_redraw,
        };
    }
    if now >= next_redraw {
        let deadline = now + interval;
        FramePacing {
            request_redraw: true,
            control_flow: ControlFlow::WaitUntil(deadline),
            next_redraw: deadline,
        }
    } else {
        FramePacing {
            request_redraw: false,
            control_flow: ControlFlow::WaitUntil(next_redraw),
            next_redraw,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alt_enter_and_f11_toggle_fullscreen_without_repeats_or_extra_modifiers() {
        let enter = Key::Named(NamedKey::Enter);
        let f11 = Key::Named(NamedKey::F11);
        let alt = ModifiersState::ALT;
        let none = ModifiersState::empty();

        // Valid toggles: F11 alone, Alt+Enter (main or numpad).
        assert!(is_fullscreen_key(
            PhysicalKey::Code(KeyCode::F11),
            &f11,
            ElementState::Pressed,
            false,
            false,
            none
        ));
        assert!(is_fullscreen_key(
            PhysicalKey::Code(KeyCode::Enter),
            &enter,
            ElementState::Pressed,
            false,
            false,
            alt
        ));
        assert!(is_fullscreen_key(
            PhysicalKey::Code(KeyCode::NumpadEnter),
            &enter,
            ElementState::Pressed,
            false,
            false,
            alt
        ));

        // Reject releases, auto-repeats and synthetic focus-reconciliation keys.
        for (state, repeat, synthetic) in [
            (ElementState::Released, false, false),
            (ElementState::Pressed, true, false),
            (ElementState::Pressed, false, true),
        ] {
            assert!(!is_fullscreen_key(
                PhysicalKey::Code(KeyCode::F11),
                &f11,
                state,
                repeat,
                synthetic,
                none
            ));
            assert!(!is_fullscreen_key(
                PhysicalKey::Code(KeyCode::Enter),
                &enter,
                state,
                repeat,
                synthetic,
                alt
            ));
        }

        // Plain Enter and modified F11 or multi-modifier Alt+Enter must not toggle.
        assert!(!is_fullscreen_key(
            PhysicalKey::Code(KeyCode::Enter),
            &enter,
            ElementState::Pressed,
            false,
            false,
            none
        ));
        for extra in [
            ModifiersState::CONTROL,
            ModifiersState::SHIFT,
            ModifiersState::SUPER,
        ] {
            assert!(!is_fullscreen_key(
                PhysicalKey::Code(KeyCode::Enter),
                &enter,
                ElementState::Pressed,
                false,
                false,
                alt | extra
            ));
            assert!(!is_fullscreen_key(
                PhysicalKey::Code(KeyCode::F11),
                &f11,
                ElementState::Pressed,
                false,
                false,
                extra
            ));
        }
        assert!(!is_fullscreen_key(
            PhysicalKey::Code(KeyCode::F11),
            &f11,
            ElementState::Pressed,
            false,
            false,
            alt
        ));
        assert!(!is_fullscreen_toggle(&WindowEvent::Focused(true), alt));
    }

    #[test]
    fn cursor_pointer_rescales_cleanly_across_hidpi_monitors() {
        // Retina/4K (2x) -> 1080p (1x)
        assert_eq!(
            rescale_cursor_pointer(Some([960.0, 720.0]), 2.0, 1.0),
            Some([480.0, 360.0])
        );
        // 1080p (1x) -> 150% laptop screen (1.5x)
        assert_eq!(
            rescale_cursor_pointer(Some([400.0, 300.0]), 1.0, 1.5),
            Some([600.0, 450.0])
        );
        // Absent pointer stays absent; invalid scales leave pointer untouched.
        assert_eq!(rescale_cursor_pointer(None, 2.0, 1.0), None);
        let pointer = Some([100.0, 200.0]);
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(valid_scale_factor(bad).is_none());
            assert_eq!(rescale_cursor_pointer(pointer, bad, 1.0), pointer);
            assert_eq!(rescale_cursor_pointer(pointer, 1.0, bad), pointer);
        }
    }

    #[test]
    fn movie_audio_mutes_on_focus_loss_and_respects_engine_mixer() {
        let unity = crate::audio_bus::AudioMixer::default();
        assert_eq!(movie_audio_volume(None, unity), 1.0);
        assert_eq!(movie_audio_volume(Some(true), unity), 1.0);
        assert_eq!(movie_audio_volume(Some(false), unity), 0.0);

        let half = crate::audio_bus::AudioMixer {
            master_volume: 50,
            ..unity
        };
        assert_eq!(movie_audio_volume(Some(true), half), 0.5);
        assert_eq!(movie_audio_volume(Some(false), half), 0.0);

        let muted = crate::audio_bus::AudioMixer {
            muted: true,
            ..unity
        };
        assert_eq!(movie_audio_volume(Some(true), muted), 0.0);
    }

    #[test]
    fn frame_pacing_polls_when_visible_and_waits_when_minimized_or_occluded() {
        use crate::render_settings::FpsCap;
        let now = Instant::now();
        let interval = Duration::from_millis(16);
        let future = now + Duration::from_millis(10);

        // Visible 3D frontend uses Fifo-paced polling under Vsync.
        let active = frame_pacing(true, false, now, future, interval, FpsCap::Vsync);
        assert!(active.request_redraw);
        assert_eq!(active.control_flow, ControlFlow::Poll);

        // Unlimited also polls when visible, and still sleeps when minimized/occluded.
        let unlimited = frame_pacing(true, false, now, future, interval, FpsCap::Unlimited);
        assert!(unlimited.request_redraw);
        assert_eq!(unlimited.control_flow, ControlFlow::Poll);
        let unlimited_idle = frame_pacing(true, true, now, future, interval, FpsCap::Unlimited);
        assert!(!unlimited_idle.request_redraw);
        assert_eq!(unlimited_idle.control_flow, ControlFlow::WaitUntil(future));

        // Cap60 & Cap120 use monotonic WaitUntil pacing when visible.
        for cap in [FpsCap::Cap60, FpsCap::Cap120] {
            let cap_interval = cap.frame_interval().unwrap();
            let waiting = frame_pacing(true, false, now, future, interval, cap);
            assert!(!waiting.request_redraw);
            assert_eq!(waiting.control_flow, ControlFlow::WaitUntil(future));
            assert_eq!(waiting.next_redraw, future);

            // On-time frame advances monotonically by exact cap_interval without drift.
            let due = frame_pacing(true, false, now, now, interval, cap);
            assert!(due.request_redraw);
            assert_eq!(due.next_redraw, now + cap_interval);
            assert_eq!(due.control_flow, ControlFlow::WaitUntil(now + cap_interval));

            // After a long hitch, deadline resets forward from `now` instead of burst-spinning.
            let stale = now - Duration::from_secs(1);
            let recovered = frame_pacing(true, false, now, stale, interval, cap);
            assert!(recovered.request_redraw);
            assert_eq!(recovered.next_redraw, now + cap_interval);
        }

        // Minimized or occluded 3D frontend waits out the remaining frame interval
        // without spinning or spamming redraws on unrelated wakeups.
        let waiting = frame_pacing(true, true, now, future, interval, FpsCap::Vsync);
        assert!(!waiting.request_redraw);
        assert_eq!(waiting.control_flow, ControlFlow::WaitUntil(future));
        assert_eq!(waiting.next_redraw, future);

        // Once the deadline arrives while minimized/occluded, request one redraw
        // (keeping lobby/loading polling alive) and advance the deadline.
        let due = frame_pacing(true, true, now, now, interval, FpsCap::Vsync);
        assert!(due.request_redraw);
        assert_eq!(due.control_flow, ControlFlow::WaitUntil(now + interval));
        assert_eq!(due.next_redraw, now + interval);

        // Boot stage before intro uses the same bounded WaitUntil pacing.
        let boot_wait = frame_pacing(false, false, now, future, interval, FpsCap::Vsync);
        assert!(!boot_wait.request_redraw);
        assert_eq!(boot_wait.control_flow, ControlFlow::WaitUntil(future));
    }
}

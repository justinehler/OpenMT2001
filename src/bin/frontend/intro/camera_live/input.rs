//! Process physical events, captured before any menu/Inspection routing.
//! No tutorial/Build/UI gate belongs in these event producers.
//! The camera reads relative device motion only; the absolute window pointer
//! stays with the UI, as in the original (0x4e51c0, 0x4e4f50).
use winit::{
    event::MouseButton,
    keyboard::{KeyCode, PhysicalKey},
};

/// Snapshot of physical camera arrows `[R, L, D, U]`, mouse buttons `[L, R]`, and relative `[dx, dy]`.
pub type CameraSnapshot = ([bool; 4], [bool; 2], [i32; 2]);

#[derive(Default)]
pub struct PhysicalInput {
    left_shift: bool,
    held: [bool; 8],
    taps: [bool; 8],
    modifiers: [bool; 4],
    buttons: [bool; 2],
    delta: [i32; 2],
    remainder: [f64; 2],
    error: Option<String>,
    /// Opt-in modern camera controls (WASD pan, middle-mouse orbit/pan, wheel zoom).
    /// Always `false` in the default Original preset.
    modern_camera: bool,
    /// Physical W/A/S/D state in `[Right(D), Left(A), Down(S), Up(W)]` order.
    wasd_held: [bool; 4],
    wasd_taps: [bool; 4],
    middle_button: bool,
    /// Left/Right Alt held state (used for live `Alt+M` modern camera toggle).
    alt_held: [bool; 2],
    /// Smooth wheel zoom impulse remaining (positive = zoom in, negative = zoom out).
    wheel_zoom_pending: i32,
}

impl PhysicalInput {
    /// Zoom impulse added per scroll wheel notch when `modern_camera` is enabled.
    pub const WHEEL_ZOOM_PER_NOTCH: i32 = 18;
    /// Cap on stacked wheel zoom impulse so rapid scrolling stays controlled.
    pub const WHEEL_ZOOM_MAX_PENDING: i32 = 72;
    /// Smooth per-50Hz-tick zoom slice drained from `wheel_zoom_pending`.
    pub const WHEEL_ZOOM_STEP_PER_TICK: i32 = 6;

    pub fn set_modern_camera(&mut self, enabled: bool) {
        self.modern_camera = enabled;
        if !enabled {
            self.clear_modern_transient();
        }
    }

    pub fn modern_camera(&self) -> bool {
        self.modern_camera
    }

    pub fn middle_button(&self) -> bool {
        self.middle_button
    }

    pub fn shift_held(&self) -> bool {
        self.modifiers[2] || self.modifiers[3]
    }

    pub fn alt_held(&self) -> bool {
        self.alt_held[0] || self.alt_held[1]
    }

    /// Clear transient modern camera impulses (WASD taps and pending wheel zoom)
    /// without losing physical key release tracking.
    pub fn clear_modern_transient(&mut self) {
        self.wasd_taps = [false; 4];
        self.wheel_zoom_pending = 0;
    }

    /// Queue a smooth mouse-wheel zoom impulse when `modern_camera` is enabled.
    /// `scroll_delta < 0` is wheel-up (zoom in); `scroll_delta > 0` is wheel-down (zoom out).
    pub fn wheel_zoom(&mut self, scroll_delta: i32) {
        if !self.modern_camera || scroll_delta == 0 {
            return;
        }
        let impulse = scroll_delta
            .clamp(-4, 4)
            .saturating_mul(-Self::WHEEL_ZOOM_PER_NOTCH);
        self.wheel_zoom_pending = self
            .wheel_zoom_pending
            .saturating_add(impulse)
            .clamp(-Self::WHEEL_ZOOM_MAX_PENDING, Self::WHEEL_ZOOM_MAX_PENDING);
    }

    fn wheel_zoom_step(&self) -> i32 {
        self.wheel_zoom_pending.clamp(
            -Self::WHEEL_ZOOM_STEP_PER_TICK,
            Self::WHEEL_ZOOM_STEP_PER_TICK,
        )
    }

    /// Per-tick wheel zoom `dy` delta (sign-compensated for `invert_vertical`),
    /// or `0` when `modern_camera` is disabled, blocked, or no wheel zoom is pending.
    pub fn wheel_zoom_delta(&self, blocked: bool, invert_vertical: bool) -> i32 {
        if !self.modern_camera || blocked {
            return 0;
        }
        let step = self.wheel_zoom_step();
        if invert_vertical { -step } else { step }
    }

    pub fn key(&mut self, key: PhysicalKey, down: bool) {
        if key == PhysicalKey::Code(KeyCode::ShiftLeft) {
            self.left_shift = down;
        }
        match key {
            PhysicalKey::Code(KeyCode::AltLeft) => {
                self.alt_held[0] = down;
                return;
            }
            PhysicalKey::Code(KeyCode::AltRight) => {
                self.alt_held[1] = down;
                return;
            }
            _ => (),
        }
        let modifier = match key {
            PhysicalKey::Code(KeyCode::ControlLeft) => Some(0),
            PhysicalKey::Code(KeyCode::ControlRight) => Some(1),
            PhysicalKey::Code(KeyCode::ShiftLeft) => Some(2),
            PhysicalKey::Code(KeyCode::ShiftRight) => Some(3),
            _ => None,
        };
        if let Some(index) = modifier {
            self.modifiers[index] = down;
            return;
        }
        if let Some(wasd) = match key {
            PhysicalKey::Code(KeyCode::KeyD) => Some(0),
            PhysicalKey::Code(KeyCode::KeyA) => Some(1),
            PhysicalKey::Code(KeyCode::KeyS) => Some(2),
            PhysicalKey::Code(KeyCode::KeyW) => Some(3),
            _ => None,
        } {
            if self.modern_camera {
                self.wasd_taps[wasd] |= down && !self.wasd_held[wasd];
            }
            self.wasd_held[wasd] = down;
            return;
        }
        let index = match key {
            PhysicalKey::Code(KeyCode::ArrowRight) => 0,
            PhysicalKey::Code(KeyCode::ArrowLeft) => 1,
            PhysicalKey::Code(KeyCode::ArrowDown) => 2,
            PhysicalKey::Code(KeyCode::ArrowUp) => 3,
            PhysicalKey::Code(KeyCode::PageUp) => 4,
            PhysicalKey::Code(KeyCode::PageDown) => 5,
            PhysicalKey::Code(KeyCode::Period) => 6,
            PhysicalKey::Code(KeyCode::Comma) => 7,
            _ => return,
        };
        self.taps[index] |= down && !self.held[index];
        self.held[index] = down;
    }

    pub fn button(&mut self, button: MouseButton, down: bool) {
        match button {
            MouseButton::Left => self.buttons[0] = down,
            MouseButton::Right => self.buttons[1] = down,
            MouseButton::Middle => self.middle_button = down,
            _ => (),
        }
    }

    /// 4c2ba0 reads scan 2a only; right Shift does not select the person pool.
    pub fn left_shift(&self) -> bool {
        self.left_shift
    }
    pub fn left_ctrl(&self) -> bool {
        self.modifiers[0]
    }

    /// Relative device motion (winit `DeviceEvent::MouseMotion`), standing in
    /// for the DirectInput mouse the original polls with `GetDeviceState` in
    /// relative-axis mode (0x4e51c0). It is accumulated until the next 50 Hz
    /// callback consumes it, and keeps arriving when the OS pointer is pinned
    /// at a screen edge. Fractional counts carry over to later motion.
    /// Unsupported magnitudes fail at the next boundary rather than saturating.
    pub fn motion(&mut self, movement: [f64; 2]) {
        if !movement.into_iter().all(f64::is_finite) {
            self.error = Some("Nonfinite physical camera motion".into());
            return;
        }
        for (axis, moved) in movement.into_iter().enumerate() {
            let total = self.remainder[axis] + moved;
            let whole = total.trunc();
            if whole < f64::from(i32::MIN) || whole > f64::from(i32::MAX) {
                self.error = Some("Physical camera delta leaves signed32 domain".into());
                return;
            }
            let Some(next) = self.delta[axis].checked_add(whole as i32) else {
                self.error = Some("Accumulated physical camera delta overflow".into());
                return;
            };
            self.delta[axis] = next;
            self.remainder[axis] = total - whole;
        }
    }

    pub fn snapshot(&self) -> Result<CameraSnapshot, String> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        Ok((
            std::array::from_fn(|i| self.held[i] || self.taps[i]),
            self.buttons,
            self.delta,
        ))
    }

    /// Camera snapshot that layers opt-in modern camera controls (WASD pan,
    /// middle-mouse drag orbit/pan, and smooth wheel zoom) onto the original
    /// physical snapshot when `modern_camera` is enabled and not blocked by
    /// text entry or modals. When `modern_camera` is off or `blocked` is true,
    /// this returns `snapshot()` verbatim for 100% original parity.
    pub fn camera_snapshot(
        &self,
        blocked: bool,
        invert_vertical: bool,
    ) -> Result<CameraSnapshot, String> {
        let (mut keys, mut buttons, mut delta) = self.snapshot()?;
        if !self.modern_camera || blocked {
            return Ok((keys, buttons, delta));
        }
        for (slot, (&held, &tap)) in keys
            .iter_mut()
            .zip(self.wasd_held.iter().zip(&self.wasd_taps))
        {
            *slot |= held || tap;
        }
        if buttons == [false, false] && self.middle_button {
            if self.shift_held() {
                buttons = [true, true];
            } else {
                buttons = [false, true];
            }
        }
        let wheel_step = self.wheel_zoom_step();
        if wheel_step != 0 {
            let zoom_dy = if invert_vertical {
                -wheel_step
            } else {
                wheel_step
            };
            if buttons == [false, false] {
                buttons = [false, true];
                delta = [0, zoom_dy];
            } else if buttons == [false, true] {
                delta[1] = delta[1].saturating_add(zoom_dy);
            }
        }
        Ok((keys, buttons, delta))
    }

    pub fn district_keys(&self) -> [bool; 4] {
        [6, 7, 5, 4].map(|i| self.held[i] || self.taps[i])
    }

    pub fn flight(
        &self,
        enabled: bool,
    ) -> Result<openmt2001::camera::primary::FlightInput, String> {
        self.snapshot()?;
        Ok(openmt2001::camera::primary::FlightInput {
            enabled,
            control: self.modifiers[0] || self.modifiers[1],
            shift: self.modifiers[2] || self.modifiers[3],
            keys: std::array::from_fn(|i| self.held[i] || self.taps[i]),
            delta: self.delta,
            ..Default::default()
        })
    }

    /// Exactly one successful central consumes edges/delta, even mode4/6 or
    /// a disabled callback. Later catchup callbacks retain held input only.
    pub fn consumed(&mut self) {
        self.taps = [false; 8];
        self.wasd_taps = [false; 4];
        self.delta = [0; 2];
        let step = self.wheel_zoom_step();
        self.wheel_zoom_pending -= step;
    }

    pub fn unfocus(&mut self) {
        self.left_shift = false;
        self.held = [false; 8];
        self.taps = [false; 8];
        self.wasd_held = [false; 4];
        self.wasd_taps = [false; 4];
        self.modifiers = [false; 4];
        self.alt_held = [false; 2];
        self.buttons = [false; 2];
        self.middle_button = false;
        self.delta = [0; 2];
        self.remainder = [0.; 2];
        self.wheel_zoom_pending = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::PhysicalInput;
    #[test]
    fn citizen_pick_modifier_is_left_shift_only_and_clears_on_focus_loss() {
        use winit::keyboard::{KeyCode, PhysicalKey};
        let mut input = PhysicalInput::default();
        input.key(PhysicalKey::Code(KeyCode::ShiftRight), true);
        assert!(!input.left_shift());
        input.key(PhysicalKey::Code(KeyCode::ShiftLeft), true);
        input.consumed();
        assert!(input.left_shift());
        input.key(PhysicalKey::Code(KeyCode::ShiftLeft), false);
        assert!(!input.left_shift());
        input.key(PhysicalKey::Code(KeyCode::ShiftLeft), true);
        input.unfocus();
        assert!(!input.left_shift());
    }
    #[test]
    fn citizen_first_person_modifier_is_left_ctrl_only_and_clears_on_focus_loss() {
        use winit::keyboard::{KeyCode, PhysicalKey};
        let mut input = PhysicalInput::default();
        input.key(PhysicalKey::Code(KeyCode::ControlRight), true);
        assert!(!input.left_ctrl());
        input.key(PhysicalKey::Code(KeyCode::ControlLeft), true);
        input.consumed();
        assert!(input.left_ctrl());
        input.key(PhysicalKey::Code(KeyCode::ControlLeft), false);
        assert!(!input.left_ctrl());
        input.key(PhysicalKey::Code(KeyCode::ControlLeft), true);
        input.unfocus();
        assert!(!input.left_ctrl());
    }
    use crate::intro::process_frontend::{PhysicalSample, project_camera_sample};
    use openmt2001::camera::BlockCamera;
    use winit::event::MouseButton;

    fn camera() -> BlockCamera {
        BlockCamera {
            center: [0.; 3],
            angle: 0.,
            height: 100.,
            radius: 50.,
        }
    }

    /// One 50 Hz callback: consume the pending delta as a right-drag orbit.
    fn poll(physical: &mut PhysicalInput, camera: &mut BlockCamera) -> [i32; 2] {
        let (_, buttons, delta) = physical.snapshot().unwrap();
        assert_eq!(buttons, [false, true]);
        let mut pose = camera.tick([false; 4]);
        camera
            .right_drag(&mut pose, delta, 50, false, false, false)
            .unwrap();
        physical.consumed();
        delta
    }

    #[test]
    fn relative_motion_past_a_pinned_pointer_keeps_rotating() {
        let mut physical = PhysicalInput::default();
        let mut camera = camera();
        let right = |down| PhysicalSample::Button {
            button: MouseButton::Right,
            down,
        };
        project_camera_sample(&mut physical, None, right(true)).unwrap();
        let mut angle = camera.angle;
        for _ in 0..20 {
            // The OS pointer is pinned at the window's right edge; only the
            // device keeps reporting motion.
            for _ in 0..3 {
                project_camera_sample(&mut physical, None, PhysicalSample::Pointer).unwrap();
                project_camera_sample(&mut physical, None, PhysicalSample::Motion([2., 0.]))
                    .unwrap();
            }
            assert_eq!(poll(&mut physical, &mut camera), [6, 0]);
            assert!(camera.angle < angle, "the camera keeps turning");
            angle = camera.angle;
        }
        // Window pointer moves alone never move the camera.
        for _ in 0..3 {
            project_camera_sample(&mut physical, None, PhysicalSample::Pointer).unwrap();
        }
        assert_eq!(poll(&mut physical, &mut camera), [0, 0]);
        assert_eq!(camera.angle, angle);
    }

    #[test]
    fn yaw_clamp_applies_per_poll_and_focus_loss_clears_pending_motion() {
        let mut physical = PhysicalInput::default();
        physical.button(MouseButton::Right, true);
        let mut fast = camera();
        let mut clamped = camera();
        physical.motion([90., 0.]);
        physical.motion([40.5, 0.]);
        assert_eq!(poll(&mut physical, &mut fast), [130, 0]);
        let mut pose = clamped.tick([false; 4]);
        clamped
            .right_drag(&mut pose, [14, 0], 50, false, false, false)
            .unwrap();
        assert_eq!(
            fast.angle, clamped.angle,
            "one poll turns at most 14 counts"
        );
        // The excess is spent with that poll, not carried into the next.
        assert_eq!(poll(&mut physical, &mut fast), [0, 0]);
        assert_eq!(fast.angle, clamped.angle);

        // Only the half count carried from 40.5 remains; focus loss drops it
        // with the pending motion and the held button.
        physical.motion([7., -3.]);
        physical.unfocus();
        assert_eq!(
            physical.snapshot().unwrap(),
            ([false; 4], [false; 2], [0; 2])
        );
        physical.motion([0.5, 0.]);
        assert_eq!(physical.snapshot().unwrap().2, [0, 0]);
        physical.motion([0.5, 0.]);
        assert_eq!(physical.snapshot().unwrap().2, [1, 0]);
    }
}

#[cfg(test)]
mod flight_tests {
    use super::*;
    #[test]
    fn flight_projects_both_modifier_sides_height_keys_and_ignores_punctuation() {
        for code in [
            KeyCode::ShiftLeft,
            KeyCode::ShiftRight,
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
        ] {
            let mut p = PhysicalInput::default();
            p.key(PhysicalKey::Code(code), true);
            let i = p.flight(true).unwrap();
            assert_eq!(
                i.shift,
                matches!(code, KeyCode::ShiftLeft | KeyCode::ShiftRight)
            );
            assert_eq!(
                i.control,
                matches!(code, KeyCode::ControlLeft | KeyCode::ControlRight)
            );
            p.unfocus();
            assert!(!p.flight(true).unwrap().shift);
            assert!(!p.flight(true).unwrap().control);
        }
        let mut p = PhysicalInput::default();
        for code in [KeyCode::Period, KeyCode::Comma] {
            p.key(PhysicalKey::Code(code), true);
        }
        assert_eq!(p.flight(true).unwrap().keys, [false; 6]);
        p.key(PhysicalKey::Code(KeyCode::PageDown), true);
        p.key(PhysicalKey::Code(KeyCode::PageUp), true);
        for _ in 0..3 {
            assert_eq!(&p.flight(true).unwrap().keys[4..], [true, true]);
            p.consumed();
        }
        p.key(PhysicalKey::Code(KeyCode::PageDown), false);
        p.key(PhysicalKey::Code(KeyCode::PageUp), false);
        assert_eq!(p.flight(true).unwrap().keys, [false; 6]);
    }
}

#[cfg(test)]
mod modern_camera_tests {
    use super::*;
    use openmt2001::camera::BlockCamera;

    fn camera() -> BlockCamera {
        BlockCamera {
            center: [0.; 3],
            angle: 0.5,
            height: 100.,
            radius: 50.,
        }
    }

    #[test]
    fn disabled_by_default_preserves_100_percent_original_behavior() {
        let mut input = PhysicalInput::default();
        assert!(!input.modern_camera());

        for code in [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD] {
            input.key(PhysicalKey::Code(code), true);
        }
        input.button(MouseButton::Middle, true);
        input.motion([12., -6.]);
        input.wheel_zoom(-1);

        // With modern_camera = false, WASD, middle-mouse, and wheel zoom have zero effect.
        assert_eq!(
            input.camera_snapshot(false, false).unwrap(),
            ([false; 4], [false; 2], [12, -6])
        );
        assert_eq!(input.wheel_zoom_delta(false, false), 0);

        // Original arrow keys and right-drag continue working identically.
        input.key(PhysicalKey::Code(KeyCode::ArrowUp), true);
        input.button(MouseButton::Right, true);
        let (keys, buttons, delta) = input.camera_snapshot(false, false).unwrap();
        assert_eq!(keys, [false, false, false, true]);
        assert_eq!(buttons, [false, true]);
        assert_eq!(delta, [12, -6]);
    }

    #[test]
    fn wasd_pans_relative_to_heading_and_blocks_during_text_input() {
        let mut input = PhysicalInput::default();
        input.set_modern_camera(true);

        for (code, expected_keys) in [
            (KeyCode::KeyD, [true, false, false, false]),
            (KeyCode::KeyA, [false, true, false, false]),
            (KeyCode::KeyS, [false, false, true, false]),
            (KeyCode::KeyW, [false, false, false, true]),
        ] {
            input.key(PhysicalKey::Code(code), true);
            // Active when text entry is NOT focused.
            let (keys, _, _) = input.camera_snapshot(false, false).unwrap();
            assert_eq!(keys, expected_keys, "{code:?}");

            // Matches identical Arrow key panning relative to current heading.
            let mut modern_cam = camera();
            let mut arrow_cam = camera();
            modern_cam.tick(keys);
            arrow_cam.tick(expected_keys);
            assert_eq!(modern_cam.center, arrow_cam.center);
            assert_ne!(modern_cam.center, [0.; 3]);

            // Blocked completely when chat/save/profile text input is focused!
            assert_eq!(
                input.camera_snapshot(true, false).unwrap().0,
                [false; 4],
                "{code:?} must not pan during text entry"
            );
            input.key(PhysicalKey::Code(code), false);
            input.consumed();
        }
    }

    #[test]
    fn middle_mouse_orbits_and_shift_middle_mouse_pans_unless_blocked() {
        let mut input = PhysicalInput::default();
        input.set_modern_camera(true);
        input.button(MouseButton::Middle, true);
        input.motion([10., 4.]);

        // Plain middle-mouse drag maps to orbit ([false, true]).
        let (_, buttons, delta) = input.camera_snapshot(false, false).unwrap();
        assert_eq!(buttons, [false, true]);
        assert_eq!(delta, [10, 4]);
        let mut cam = camera();
        let initial_angle = cam.angle;
        let mut pose = cam.tick([false; 4]);
        cam.right_drag(&mut pose, delta, 50, false, false, false)
            .unwrap();
        assert_ne!(cam.angle, initial_angle, "middle-drag orbits yaw");

        // Blocked while text/modal is focused.
        assert_eq!(
            input.camera_snapshot(true, false).unwrap().1,
            [false, false]
        );

        // Shift + middle-mouse drag maps to smooth pan ([true, true]).
        input.key(PhysicalKey::Code(KeyCode::ShiftLeft), true);
        let (_, buttons, delta) = input.camera_snapshot(false, false).unwrap();
        assert_eq!(buttons, [true, true]);
        assert_eq!(delta, [10, 4]);
        let mut pan_cam = camera();
        pan_cam.pan_drag(delta, 50).unwrap();
        assert_ne!(pan_cam.center, [0.; 3], "Shift+middle-drag pans center");

        // Unfocus clears middle button & modifiers.
        input.unfocus();
        assert!(!input.middle_button());
        assert_eq!(
            input.camera_snapshot(false, false).unwrap(),
            ([false; 4], [false; 2], [0, 0])
        );
    }

    #[test]
    fn mouse_wheel_zooms_smoothly_across_ticks_and_respects_block_and_invert() {
        let mut input = PhysicalInput::default();
        input.set_modern_camera(true);

        // Wheel UP (scroll_delta = -1) zooms IN smoothly over multiple ticks.
        input.wheel_zoom(-1);
        assert_eq!(
            input.wheel_zoom_delta(true, false),
            0,
            "blocked during text"
        );
        let mut cam = camera();
        let start_height = cam.height;
        let start_angle = cam.angle;
        let mut zoom_ticks = 0;
        for _ in 0..8 {
            let (_, buttons, delta) = input.camera_snapshot(false, false).unwrap();
            if buttons == [false, true] && delta[1] != 0 {
                zoom_ticks += 1;
                assert_eq!(delta[0], 0, "wheel zoom never alters yaw");
                let mut pose = cam.tick([false; 4]);
                cam.right_drag(&mut pose, delta, 50, false, false, false)
                    .unwrap();
            }
            input.consumed();
        }
        assert!(zoom_ticks >= 2, "wheel zoom spreads smoothly over ticks");
        assert!(
            cam.height < start_height,
            "wheel up zooms in (lowers height)"
        );
        assert_eq!(cam.angle, start_angle);

        // Wheel DOWN (scroll_delta = +1) zooms OUT even when invert_vertical = true.
        let before_out = cam.height;
        input.wheel_zoom(1);
        for _ in 0..8 {
            let (_, buttons, delta) = input.camera_snapshot(false, true).unwrap();
            if buttons == [false, true] && delta[1] != 0 {
                let mut pose = cam.tick([false; 4]);
                cam.right_drag(&mut pose, delta, 50, true, false, false)
                    .unwrap();
            }
            input.consumed();
        }
        assert!(
            cam.height > before_out,
            "wheel down zooms out (raises height)"
        );

        // Disabling modern_camera immediately cancels pending wheel zoom.
        input.wheel_zoom(-2);
        input.set_modern_camera(false);
        assert_eq!(input.wheel_zoom_delta(false, false), 0);
    }
}

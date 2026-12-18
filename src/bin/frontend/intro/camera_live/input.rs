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
    /// Opt-in Modern Camera sensitivity percentage (`50..=200`, default `100`).
    /// 100% no-op when `modern_camera` is false.
    camera_speed: u8,
    /// Opt-in screen-edge camera panning toggle (`true` by default; active only
    /// when `modern_camera` is enabled).
    edge_scroll: bool,
    /// Active screen-edge pan directions in `[Right, Left, Down, Up]` order.
    edge_pan: [bool; 4],
    /// Fractional accumulator (`0..100`, initialized to `50` for rounded half-step
    /// first-tick response) used to pace WASD / edge-scroll pan speed cleanly.
    modern_pan_accum: u16,
    /// Physical W/A/S/D state in `[Right(D), Left(A), Down(S), Up(W)]` order.
    wasd_held: [bool; 4],
    wasd_taps: [bool; 4],
    middle_button: bool,
    /// Left/Right Alt held state (used for live `Alt+M` modern camera toggle).
    alt_held: [bool; 2],
    /// Smooth wheel zoom impulse remaining (positive = zoom in, negative = zoom out).
    wheel_zoom_pending: i32,
    /// The window has input focus. An unfocused window still hears the pointer
    /// sliding over it, but that must never pan its camera from the screen edge.
    focused: bool,
    /// Active analog gamepad camera axes (zero when idle or no controller used).
    gamepad_camera: crate::gamepad::CameraAxes,
}

impl Default for PhysicalInput {
    fn default() -> Self {
        Self {
            left_shift: false,
            held: [false; 8],
            taps: [false; 8],
            modifiers: [false; 4],
            buttons: [false; 2],
            delta: [0; 2],
            remainder: [0.; 2],
            error: None,
            modern_camera: false,
            camera_speed: 100,
            edge_scroll: true,
            edge_pan: [false; 4],
            modern_pan_accum: 50,
            wasd_held: [false; 4],
            wasd_taps: [false; 4],
            middle_button: false,
            alt_held: [false; 2],
            wheel_zoom_pending: 0,
            focused: true,
            gamepad_camera: Default::default(),
        }
    }
}

/// Scale an integer camera delta/impulse by `speed_percent` (`50..=200`),
/// returning `base` verbatim at `100%` and preserving sign for non-zero inputs.
pub fn scale_camera_value(base: i32, speed_percent: u8) -> i32 {
    let speed = i32::from(speed_percent.clamp(50, 200));
    if base == 0 || speed == 100 {
        return base;
    }
    let numerator = i64::from(base) * i64::from(speed);
    let rounded = if numerator >= 0 {
        (numerator + 50) / 100
    } else {
        (numerator - 50) / 100
    };
    let clamped = rounded.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    if clamped == 0 { base.signum() } else { clamped }
}

/// Compute screen-edge pan directions `[Right, Left, Down, Up]` from window
/// cursor coordinates and window pixel dimensions.
pub fn edge_pan_directions(pointer: Option<[f64; 2]>, size: [u32; 2], margin: f64) -> [bool; 4] {
    let Some([x, y]) = pointer else {
        return [false; 4];
    };
    if size[0] == 0 || size[1] == 0 || !x.is_finite() || !y.is_finite() {
        return [false; 4];
    }
    let w = f64::from(size[0]);
    let h = f64::from(size[1]);
    if x < 0.0 || y < 0.0 || x > w || y > h {
        return [false; 4];
    }
    let margin = margin.max(0.0);
    let mut right = x >= (w - margin).max(0.0);
    let mut left = x <= margin;
    if left && right {
        left = false;
        right = false;
    }
    let mut down = y >= (h - margin).max(0.0);
    let mut up = y <= margin;
    if up && down {
        up = false;
        down = false;
    }
    [right, left, down, up]
}

impl PhysicalInput {
    /// Zoom impulse added per scroll wheel notch when `modern_camera` is enabled.
    pub const WHEEL_ZOOM_PER_NOTCH: i32 = 18;
    /// Cap on stacked wheel zoom impulse so rapid scrolling stays controlled.
    pub const WHEEL_ZOOM_MAX_PENDING: i32 = 72;
    /// Smooth per-50Hz-tick zoom slice drained from `wheel_zoom_pending`.
    pub const WHEEL_ZOOM_STEP_PER_TICK: i32 = 6;
    /// Window-edge margin (in physical pixels) that activates opt-in edge scrolling.
    pub const EDGE_SCROLL_MARGIN: f64 = 12.0;

    pub fn set_modern_camera(&mut self, enabled: bool) {
        self.modern_camera = enabled;
        if !enabled {
            self.clear_modern_transient();
        }
    }

    pub fn modern_camera(&self) -> bool {
        self.modern_camera
    }

    pub fn set_camera_speed(&mut self, speed_percent: u8) {
        self.camera_speed = speed_percent.clamp(50, 200);
    }

    #[cfg(test)]
    pub fn camera_speed(&self) -> u8 {
        self.camera_speed
    }

    pub fn set_edge_scroll(&mut self, enabled: bool) {
        self.edge_scroll = enabled;
        if !enabled {
            self.edge_pan = [false; 4];
        }
    }

    /// Update live analog camera axes from the gamepad controller.
    /// Zero axes are a strict no-op, preserving Original parity.
    pub fn set_gamepad_camera(&mut self, axes: crate::gamepad::CameraAxes) {
        self.gamepad_camera = axes;
    }

    #[cfg(test)]
    pub fn edge_scroll(&self) -> bool {
        self.edge_scroll
    }

    /// Update screen-edge pan flags from window pointer coordinates and size.
    /// Always suppressed when `edge_scroll` or `modern_camera` is false, and
    /// while the window is unfocused.
    pub fn set_edge_pointer(&mut self, pointer: Option<[f64; 2]>, size: [u32; 2]) {
        if !self.focused || !self.modern_camera || !self.edge_scroll {
            self.edge_pan = [false; 4];
            return;
        }
        self.edge_pan = edge_pan_directions(pointer, size, Self::EDGE_SCROLL_MARGIN);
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

    /// Scale a middle-mouse drag delta by `camera_speed` when `modern_camera` is
    /// active; 100% no-op when `modern_camera` is false or `camera_speed == 100`.
    pub fn scale_modern_delta(&self, delta: [i32; 2]) -> [i32; 2] {
        if !self.modern_camera || self.camera_speed == 100 {
            return delta;
        }
        [
            scale_camera_value(delta[0], self.camera_speed),
            scale_camera_value(delta[1], self.camera_speed),
        ]
    }

    /// Active modern pan directions (WASD plus screen-edge scroll when enabled
    /// and not dragging) in `[Right, Left, Down, Up]` order.
    pub fn modern_pan_keys(&self, blocked: bool) -> [bool; 4] {
        if !self.modern_camera || blocked {
            return [false; 4];
        }
        let allow_edge = self.edge_scroll && self.buttons == [false, false] && !self.middle_button;
        std::array::from_fn(|i| {
            self.wasd_held[i] || self.wasd_taps[i] || (allow_edge && self.edge_pan[i])
        })
    }

    /// Number of modern pan steps (`0`, `1`, or `2`) to apply on the current
    /// 50 Hz tick according to `camera_speed`. Returns `1` whenever
    /// `modern_camera` is disabled or `camera_speed == 100`.
    pub fn modern_pan_steps(&self) -> u8 {
        if !self.modern_camera || self.camera_speed == 100 {
            return 1;
        }
        let speed = u16::from(self.camera_speed.clamp(50, 200));
        ((self.modern_pan_accum + speed) / 100) as u8
    }

    /// Clear transient modern camera impulses (WASD taps, edge pan, and pending
    /// wheel zoom) without losing physical key release tracking.
    pub fn clear_modern_transient(&mut self) {
        self.wasd_taps = [false; 4];
        self.edge_pan = [false; 4];
        self.modern_pan_accum = 50;
        self.wheel_zoom_pending = 0;
    }

    /// Queue a smooth mouse-wheel zoom impulse when `modern_camera` is enabled.
    /// `scroll_delta < 0` is wheel-up (zoom in); `scroll_delta > 0` is wheel-down (zoom out).
    pub fn wheel_zoom(&mut self, scroll_delta: i32) {
        if !self.modern_camera || scroll_delta == 0 {
            return;
        }
        let per_notch = scale_camera_value(Self::WHEEL_ZOOM_PER_NOTCH, self.camera_speed);
        let max_pending = scale_camera_value(Self::WHEEL_ZOOM_MAX_PENDING, self.camera_speed);
        let impulse = scroll_delta.clamp(-4, 4).saturating_mul(-per_notch);
        self.wheel_zoom_pending = self
            .wheel_zoom_pending
            .saturating_add(impulse)
            .clamp(-max_pending, max_pending);
    }

    fn wheel_zoom_step(&self) -> i32 {
        let step = scale_camera_value(Self::WHEEL_ZOOM_STEP_PER_TICK, self.camera_speed);
        self.wheel_zoom_pending.clamp(-step, step)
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
        if blocked {
            return Ok((keys, buttons, delta));
        }
        if self.modern_camera {
            let modern_keys = self.modern_pan_keys(false);
            if self.modern_pan_steps() > 0 {
                for (slot, active) in keys.iter_mut().zip(modern_keys) {
                    *slot |= active;
                }
            }
            if buttons == [false, false] && self.middle_button {
                delta = self.scale_modern_delta(delta);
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
        }
        if !self.gamepad_camera.is_zero() {
            let gp = self.gamepad_camera;
            let orbit_dx = (gp.orbit_x * 10.0).round() as i32;
            // Positive dy zooms in (matching wheel_zoom); gp.zoom = rt - lt (+1 = RT zoom in).
            let raw_zoom_dy = (gp.zoom * 12.0).round() as i32;
            let zoom_dy = if invert_vertical {
                -raw_zoom_dy
            } else {
                raw_zoom_dy
            };
            let pan_dx = (gp.pan_x * 9.0).round() as i32;
            let pan_dy = (-gp.pan_y * 9.0).round() as i32;
            if orbit_dx != 0 || zoom_dy != 0 {
                if buttons == [false, false] {
                    buttons = [false, true];
                    delta = [orbit_dx, zoom_dy];
                } else if buttons == [false, true] {
                    delta[0] = delta[0].saturating_add(orbit_dx);
                    delta[1] = delta[1].saturating_add(zoom_dy);
                }
                // Allow simultaneous directional pan while orbiting or zooming.
                if gp.pan_x > 0.35 {
                    keys[0] = true;
                } else if gp.pan_x < -0.35 {
                    keys[1] = true;
                }
                if gp.pan_y < -0.35 {
                    keys[2] = true;
                } else if gp.pan_y > 0.35 {
                    keys[3] = true;
                }
            } else if (pan_dx != 0 || pan_dy != 0) && buttons == [false, false] {
                buttons = [true, true];
                delta = [pan_dx, pan_dy];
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
        if self.modern_camera && self.camera_speed != 100 {
            let any_pan = self.modern_pan_keys(false).into_iter().any(|k| k);
            if any_pan {
                let speed = u16::from(self.camera_speed.clamp(50, 200));
                self.modern_pan_accum = (self.modern_pan_accum + speed) % 100;
            } else {
                self.modern_pan_accum = 50;
            }
        }
        self.taps = [false; 8];
        self.wasd_taps = [false; 4];
        self.delta = [0; 2];
        let step = self.wheel_zoom_step();
        self.wheel_zoom_pending -= step;
    }

    /// Follow the window's real focus. Losing it also drops any edge pan.
    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.edge_pan = [false; 4];
        }
    }

    pub fn unfocus(&mut self) {
        self.focused = false;
        self.release_held();
    }

    /// Forget every held key, button, modifier and pending motion while the
    /// window keeps its focus, as a modal takes input away from the camera.
    pub fn release_held(&mut self) {
        self.left_shift = false;
        self.held = [false; 8];
        self.taps = [false; 8];
        self.wasd_held = [false; 4];
        self.wasd_taps = [false; 4];
        self.edge_pan = [false; 4];
        self.modern_pan_accum = 50;
        self.modifiers = [false; 4];
        self.alt_held = [false; 2];
        self.buttons = [false; 2];
        self.middle_button = false;
        self.delta = [0; 2];
        self.remainder = [0.; 2];
        self.wheel_zoom_pending = 0;
        self.gamepad_camera = Default::default();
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

    #[test]
    fn camera_speed_scales_modern_pan_middle_drag_and_wheel_zoom_and_is_noop_when_off() {
        // Pure scaling helper checks.
        assert_eq!(scale_camera_value(10, 50), 5);
        assert_eq!(scale_camera_value(10, 100), 10);
        assert_eq!(scale_camera_value(10, 150), 15);
        assert_eq!(scale_camera_value(10, 200), 20);
        assert_eq!(scale_camera_value(-10, 50), -5);
        assert_eq!(scale_camera_value(1, 50), 1);
        assert_eq!(scale_camera_value(0, 200), 0);

        // When modern_camera = false, camera_speed has zero effect on any input.
        let mut off = PhysicalInput::default();
        off.set_camera_speed(200);
        assert_eq!(off.camera_speed(), 200);
        assert_eq!(off.scale_modern_delta([10, -4]), [10, -4]);
        assert_eq!(off.modern_pan_steps(), 1);
        off.button(MouseButton::Right, true);
        off.motion([10., -4.]);
        assert_eq!(
            off.camera_snapshot(false, false).unwrap(),
            ([false; 4], [false, true], [10, -4])
        );

        // With modern_camera = true, middle-drag scales cleanly by camera_speed.
        let mut on = PhysicalInput::default();
        on.set_modern_camera(true);
        on.set_camera_speed(150);
        on.button(MouseButton::Middle, true);
        on.motion([10., -4.]);
        let (_, buttons, delta) = on.camera_snapshot(false, false).unwrap();
        assert_eq!(buttons, [false, true]);
        assert_eq!(delta, [15, -6]);

        // Wheel zoom scales by camera_speed (50% vs 200%).
        let mut slow_zoom = PhysicalInput::default();
        slow_zoom.set_modern_camera(true);
        slow_zoom.set_camera_speed(50);
        slow_zoom.wheel_zoom(-1);
        assert_eq!(slow_zoom.wheel_zoom_delta(false, false), 3);

        let mut fast_zoom = PhysicalInput::default();
        fast_zoom.set_modern_camera(true);
        fast_zoom.set_camera_speed(200);
        fast_zoom.wheel_zoom(-1);
        assert_eq!(fast_zoom.wheel_zoom_delta(false, false), 12);

        // WASD pan step pacing averages exact 50%, 100%, 150%, 200% over ticks.
        for (speed, expected_total) in [(50u8, 10u32), (100, 20), (150, 30), (200, 40)] {
            let mut paced = PhysicalInput::default();
            paced.set_modern_camera(true);
            paced.set_camera_speed(speed);
            paced.key(PhysicalKey::Code(KeyCode::KeyW), true);
            let mut total_steps = 0u32;
            for _ in 0..20 {
                let steps = paced.modern_pan_steps();
                let (keys, _, _) = paced.camera_snapshot(false, false).unwrap();
                assert_eq!(keys[3], steps > 0);
                total_steps += u32::from(steps);
                paced.consumed();
            }
            assert_eq!(total_steps, expected_total, "speed={speed}%");
        }
    }

    #[test]
    fn edge_scroll_toggle_suppresses_edge_pan_while_preserving_keyboard_and_drag() {
        assert_eq!(
            edge_pan_directions(Some([4.0, 240.0]), [640, 480], 12.0),
            [false, true, false, false]
        );
        assert_eq!(
            edge_pan_directions(Some([635.0, 5.0]), [640, 480], 12.0),
            [true, false, false, true]
        );
        assert_eq!(
            edge_pan_directions(Some([320.0, 240.0]), [640, 480], 12.0),
            [false; 4]
        );
        // Outside window bounds (e.g. another monitor) never triggers edge scroll.
        assert_eq!(
            edge_pan_directions(Some([-5.0, 240.0]), [640, 480], 12.0),
            [false; 4]
        );

        let mut input = PhysicalInput::default();
        assert!(input.edge_scroll());
        // With modern_camera = false, edge pointer never moves the camera (original parity).
        input.set_edge_pointer(Some([2.0, 240.0]), [1280, 720]);
        assert_eq!(input.camera_snapshot(false, false).unwrap().0, [false; 4]);

        // With modern_camera = true and edge_scroll = true, left edge pans left.
        input.set_modern_camera(true);
        input.set_edge_pointer(Some([2.0, 240.0]), [1280, 720]);
        assert_eq!(
            input.camera_snapshot(false, false).unwrap().0,
            [false, true, false, false]
        );
        // Blocked during modals/text entry.
        assert_eq!(input.camera_snapshot(true, false).unwrap().0, [false; 4]);

        // Disabling edge_scroll immediately suppresses edge panning while keeping
        // keyboard (WASD/Arrows) and middle-mouse drag working cleanly!
        input.set_edge_scroll(false);
        input.set_edge_pointer(Some([2.0, 240.0]), [1280, 720]);
        assert_eq!(input.camera_snapshot(false, false).unwrap().0, [false; 4]);
        input.key(PhysicalKey::Code(KeyCode::KeyD), true);
        assert_eq!(
            input.camera_snapshot(false, false).unwrap().0,
            [true, false, false, false]
        );
        input.button(MouseButton::Middle, true);
        input.motion([8., 2.]);
        let (_, buttons, delta) = input.camera_snapshot(false, false).unwrap();
        assert_eq!(buttons, [false, true]);
        assert_eq!(delta, [8, 2]);
    }

    #[test]
    fn an_unfocused_window_never_edge_pans_until_focus_returns() {
        let mut input = PhysicalInput::default();
        input.set_modern_camera(true);
        input.set_edge_pointer(Some([2.0, 240.0]), [1280, 720]);
        assert_eq!(
            input.camera_snapshot(false, false).unwrap().0,
            [false, true, false, false]
        );
        // Focus loss drops the pan at once, and the pointer sliding over the
        // window while another application has focus cannot start one.
        input.unfocus();
        assert_eq!(input.camera_snapshot(false, false).unwrap().0, [false; 4]);
        input.set_edge_pointer(Some([2.0, 240.0]), [1280, 720]);
        assert_eq!(input.camera_snapshot(false, false).unwrap().0, [false; 4]);
        assert_eq!(input.modern_pan_keys(false), [false; 4]);
        input.set_focused(true);
        input.set_edge_pointer(Some([2.0, 240.0]), [1280, 720]);
        assert_eq!(
            input.camera_snapshot(false, false).unwrap().0,
            [false, true, false, false]
        );
    }

    #[test]
    fn releasing_held_input_for_a_modal_keeps_the_window_focused() {
        let mut input = PhysicalInput::default();
        input.set_modern_camera(true);
        input.key(PhysicalKey::Code(KeyCode::ArrowRight), true);
        input.key(PhysicalKey::Code(KeyCode::Comma), true);
        input.button(MouseButton::Right, true);
        input.release_held();
        assert_eq!(input.snapshot().unwrap(), ([false; 4], [false; 2], [0; 2]));
        assert_eq!(input.district_keys(), [false; 4]);
        // The window never lost focus, so edge scroll still works afterwards.
        input.set_edge_pointer(Some([2.0, 240.0]), [1280, 720]);
        assert_eq!(
            input.camera_snapshot(false, false).unwrap().0,
            [false, true, false, false]
        );
    }

    #[test]
    fn gamepad_triggers_zoom_in_with_rt_and_out_with_lt() {
        let mut input = PhysicalInput::default();
        // RT (+1.0) produces positive dy (zoom in, matching scroll-up wheel_zoom).
        input.set_gamepad_camera(crate::gamepad::CameraAxes {
            zoom: 1.0,
            ..Default::default()
        });
        let (_, buttons, delta) = input.camera_snapshot(false, false).unwrap();
        assert_eq!(buttons, [false, true]);
        assert!(
            delta[1] > 0,
            "RT zoom in must yield positive dy, got {delta:?}"
        );

        // LT (-1.0) produces negative dy (zoom out).
        input.set_gamepad_camera(crate::gamepad::CameraAxes {
            zoom: -1.0,
            ..Default::default()
        });
        let (_, buttons, delta) = input.camera_snapshot(false, false).unwrap();
        assert_eq!(buttons, [false, true]);
        assert!(
            delta[1] < 0,
            "LT zoom out must yield negative dy, got {delta:?}"
        );
    }
}

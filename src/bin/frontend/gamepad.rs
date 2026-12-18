//! Cross-platform native controller / gamepad support (Xbox, PlayStation, Steam Deck, MFi).
//!
//! Backends use native OS APIs with zero external C toolchain dependencies:
//! - **macOS:** Apple `GameController.framework` (`GCController` / `GCExtendedGamepad`) via
//!   `objc2-game-controller`, supporting Bluetooth & USB Xbox/DualSense/Switch/MFi pads with
//!   zero Input Monitoring privacy prompts.
//! - **Windows:** Native XInput (`XInputGetState`) via `windows-sys`.
//! - **Linux / Steam Deck:** Non-blocking kernel `evdev` (`/dev/input/event*`) via `libc`.
//!
//! Strictly a no-op when no controller is connected or moved, preserving 100% bit-identity
//! for keyboard/mouse play and `Preset::Original`.
use std::time::{Duration, Instant};

const STICK_DEADZONE: f32 = 0.16;
const TRIGGER_DEADZONE: f32 = 0.12;
const CURSOR_BASE_SPEED_PX_PER_SEC: f32 = 360.0;
const CURSOR_MAGNETISM_FACTOR: f32 = 0.42;
const DPAD_REPEAT_INITIAL: Duration = Duration::from_millis(340);
const DPAD_REPEAT_INTERVAL: Duration = Duration::from_millis(110);
const SCROLL_REPEAT_INTERVAL: Duration = Duration::from_millis(120);
const MAX_DT_SECS: f32 = 0.1;

/// Live controller configuration synchronized from `RenderSettings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub cursor_speed: u16,
    pub camera_speed: u8,
    pub magnetism: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            cursor_speed: 100,
            camera_speed: 100,
            magnetism: true,
        }
    }
}

/// Digital button states normalized to Xbox standard layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub lb: bool,
    pub rb: bool,
    pub view: bool,
    pub start: bool,
    pub l3: bool,
    pub r3: bool,
    pub dpad_up: bool,
    pub dpad_down: bool,
    pub dpad_left: bool,
    pub dpad_right: bool,
}

impl Buttons {
    pub fn any(self) -> bool {
        self.a
            || self.b
            || self.x
            || self.y
            || self.lb
            || self.rb
            || self.view
            || self.start
            || self.l3
            || self.r3
            || self.dpad_up
            || self.dpad_down
            || self.dpad_left
            || self.dpad_right
    }
}

/// Normalized hardware snapshot produced by each platform backend.
///
/// Axes use `+x = right`, `+y = up` (`-1.0..=1.0`), triggers `0.0..=1.0`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawSnapshot {
    pub connected: bool,
    pub name: String,
    pub left_x: f32,
    pub left_y: f32,
    pub right_x: f32,
    pub right_y: f32,
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub buttons: Buttons,
}

/// Smooth analog camera axes emitted per frame (all zero when idle).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CameraAxes {
    /// Horizontal pan (`-1..=1`, `+ = right`).
    pub pan_x: f32,
    /// Vertical pan (`-1..=1`, `+ = up / forward`).
    pub pan_y: f32,
    /// Horizontal orbit (`-1..=1`, `+ = rotate right / clockwise`).
    pub orbit_x: f32,
    /// Zoom (`-1..=1`, `+ = zoom in (RT)`, `- = zoom out (LT)`).
    pub zoom: f32,
}

impl CameraAxes {
    pub fn is_zero(self) -> bool {
        self.pan_x == 0.0 && self.pan_y == 0.0 && self.orbit_x == 0.0 && self.zoom == 0.0
    }
}

/// D-Pad directional pulses (initial press + repeat while held).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DpadEvents {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
}

/// Semantic per-frame actions synthesized from the active controller.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameActions {
    /// Updated virtual cursor position in logical `640x480` UI coordinates.
    pub cursor_moved: Option<[f32; 2]>,
    /// Left click (`A`) press/release edge (`Some(true)` = pressed, `Some(false)` = released).
    pub left_button: Option<bool>,
    /// Right click (`B`) press/release edge when routed as pointer button.
    pub right_button: Option<bool>,
    /// Discrete scroll steps (positive = scroll down, negative = scroll up).
    pub scroll_steps: i32,
    /// Analog camera movement for the live city view.
    pub camera: CameraAxes,
    /// Fresh press edges (true for one frame on press).
    pub a_pressed: bool,
    pub a_released: bool,
    pub b_pressed: bool,
    pub b_released: bool,
    pub x_pressed: bool,
    pub y_pressed: bool,
    pub lb_pressed: bool,
    pub rb_pressed: bool,
    pub start_pressed: bool,
    pub view_pressed: bool,
    pub l3_pressed: bool,
    pub r3_pressed: bool,
    /// Initial press + repeat pulses for the D-Pad.
    pub dpad: DpadEvents,
    /// Current `A` held level (used e.g. for drag-footprint sizing).
    pub a_held: bool,
}

/// Apply radial deadzone and non-linear precision curve (`mag^1.8`) to a 2D stick.
pub fn shape_stick(x: f32, y: f32, deadzone: f32) -> [f32; 2] {
    if !x.is_finite() || !y.is_finite() {
        return [0.0, 0.0];
    }
    let x = x.clamp(-1.0, 1.0);
    let y = y.clamp(-1.0, 1.0);
    let mag = (x * x + y * y).sqrt();
    if mag <= deadzone || !mag.is_finite() {
        return [0.0, 0.0];
    }
    let normalized = ((mag - deadzone) / (1.0 - deadzone)).clamp(0.0, 1.0);
    let curved = normalized.powf(1.8);
    let scale = curved / mag;
    [x * scale, y * scale]
}

/// Apply deadzone to an analog trigger (`0..=1`).
pub fn shape_trigger(value: f32, deadzone: f32) -> f32 {
    if !value.is_finite() {
        return 0.0;
    }
    let v = value.clamp(0.0, 1.0);
    if v <= deadzone {
        0.0
    } else {
        ((v - deadzone) / (1.0 - deadzone)).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct RepeatState {
    held: bool,
    next_fire: Option<Instant>,
}

impl RepeatState {
    fn reset(&mut self) {
        self.held = false;
        self.next_fire = None;
    }

    fn update(&mut self, down: bool, now: Instant) -> bool {
        if !down {
            self.reset();
            return false;
        }
        if !self.held {
            self.held = true;
            self.next_fire = Some(now + DPAD_REPEAT_INITIAL);
            return true;
        }
        if self.next_fire.is_some_and(|next| now >= next) {
            self.next_fire = Some(now + DPAD_REPEAT_INTERVAL);
            return true;
        }
        false
    }
}

/// Stateful controller input processor (platform-independent, fully unit-testable).
pub struct GamepadController {
    backend: PlatformBackend,
    config: Config,
    connected: bool,
    device_name: Option<String>,
    /// True once the player uses the controller; yields back to mouse/keyboard on pointer/key input.
    active: bool,
    /// Virtual cursor position in logical `640x480` coordinates.
    cursor: [f32; 2],
    prev_buttons: Buttons,
    last_poll: Option<Instant>,
    dpad_repeat: [RepeatState; 4],
    scroll_accum: f32,
    last_scroll_emit: Option<Instant>,
}

impl Default for GamepadController {
    fn default() -> Self {
        Self::new(Config::default())
    }
}

impl GamepadController {
    pub fn new(config: Config) -> Self {
        Self {
            backend: PlatformBackend::new(),
            config,
            connected: false,
            device_name: None,
            active: false,
            cursor: [320.0, 240.0],
            prev_buttons: Buttons::default(),
            last_poll: None,
            dpad_repeat: [RepeatState::default(); 4],
            scroll_accum: 0.0,
            last_scroll_emit: None,
        }
    }

    pub fn config(&self) -> Config {
        self.config
    }

    pub fn set_config(&mut self, config: Config) {
        let was_enabled = self.config.enabled;
        self.config = config;
        if was_enabled && !config.enabled {
            self.clear_held();
            self.active = false;
        }
    }

    pub fn connected(&self) -> bool {
        self.connected
    }

    pub fn device_name(&self) -> Option<&str> {
        self.connected
            .then_some(self.device_name.as_deref())
            .flatten()
    }

    /// True while the player is actively controlling the game with a gamepad.
    pub fn active(&self) -> bool {
        self.config.enabled && self.active
    }

    pub fn cursor(&self) -> [f32; 2] {
        self.cursor
    }

    /// Snap the virtual cursor directly to a logical `640x480` position
    /// (for example when snapping across the Build Planner 7x7 grid or recentering).
    pub fn set_cursor(&mut self, logical: [f32; 2]) {
        self.cursor = [logical[0].clamp(0.0, 639.5), logical[1].clamp(0.0, 479.5)];
    }

    /// Notify that the real mouse moved; yields controller mode and syncs the
    /// virtual cursor starting point so switching back feels seamless.
    pub fn notify_mouse_activity(&mut self, logical: Option<[f32; 2]>) {
        if let Some(pos) = logical
            && pos[0].is_finite()
            && pos[1].is_finite()
        {
            self.set_cursor(pos);
        }
        self.active = false;
    }

    /// Notify that a physical keyboard key was pressed; yields active controller mode.
    pub fn notify_keyboard_activity(&mut self) {
        self.active = false;
    }

    /// Clear held buttons and transient state (e.g. on window focus loss).
    pub fn clear_held(&mut self) -> FrameActions {
        let mut actions = FrameActions::default();
        if self.prev_buttons.a {
            actions.left_button = Some(false);
            actions.a_released = true;
        }
        if self.prev_buttons.b {
            actions.right_button = Some(false);
            actions.b_released = true;
        }
        self.prev_buttons = Buttons::default();
        for repeat in &mut self.dpad_repeat {
            repeat.reset();
        }
        self.scroll_accum = 0.0;
        self.last_poll = None;
        actions
    }

    /// Poll the OS backend and compute this frame's controller actions.
    pub fn poll(
        &mut self,
        now: Instant,
        focused: bool,
        hovering_interactive: bool,
        allow_right_stick_scroll: bool,
    ) -> FrameActions {
        if !self.config.enabled {
            return FrameActions::default();
        }
        if !focused {
            return self.clear_held();
        }
        let snapshot = self.backend.poll(now);
        self.step_snapshot(
            snapshot,
            now,
            hovering_interactive,
            allow_right_stick_scroll,
        )
    }

    /// Pure state transition from a `RawSnapshot` (called by `poll` and unit tests).
    pub fn step_snapshot(
        &mut self,
        snapshot: RawSnapshot,
        now: Instant,
        hovering_interactive: bool,
        allow_right_stick_scroll: bool,
    ) -> FrameActions {
        let dt = self
            .last_poll
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(1.0 / 60.0)
            .clamp(0.0, MAX_DT_SECS);
        self.last_poll = Some(now);

        self.connected = snapshot.connected;
        if !snapshot.connected {
            self.device_name = None;
            return self.clear_held();
        }
        let sanitized = sanitize_device_name(&snapshot.name);
        if self.device_name.as_deref() != Some(sanitized.as_str()) {
            self.device_name = Some(sanitized);
        }

        let left = shape_stick(snapshot.left_x, snapshot.left_y, STICK_DEADZONE);
        let right = shape_stick(snapshot.right_x, snapshot.right_y, STICK_DEADZONE);
        let lt = shape_trigger(snapshot.left_trigger, TRIGGER_DEADZONE);
        let rt = shape_trigger(snapshot.right_trigger, TRIGGER_DEADZONE);
        let b = snapshot.buttons;
        let prev = self.prev_buttons;

        let any_input =
            left != [0.0, 0.0] || right != [0.0, 0.0] || lt > 0.0 || rt > 0.0 || b.any();
        let just_activated = !self.active && any_input;
        if any_input {
            self.active = true;
        }

        let mut actions = FrameActions {
            a_pressed: b.a && !prev.a,
            a_released: !b.a && prev.a,
            b_pressed: b.b && !prev.b,
            b_released: !b.b && prev.b,
            x_pressed: b.x && !prev.x,
            y_pressed: b.y && !prev.y,
            lb_pressed: b.lb && !prev.lb,
            rb_pressed: b.rb && !prev.rb,
            start_pressed: b.start && !prev.start,
            view_pressed: b.view && !prev.view,
            l3_pressed: b.l3 && !prev.l3,
            r3_pressed: b.r3 && !prev.r3,
            a_held: b.a,
            ..Default::default()
        };
        if b.a != prev.a {
            actions.left_button = Some(b.a);
        }
        if b.b != prev.b {
            actions.right_button = Some(b.b);
        }

        actions.dpad = DpadEvents {
            up: self.dpad_repeat[0].update(b.dpad_up, now),
            down: self.dpad_repeat[1].update(b.dpad_down, now),
            left: self.dpad_repeat[2].update(b.dpad_left, now),
            right: self.dpad_repeat[3].update(b.dpad_right, now),
        };

        // L3 recenters the virtual cursor to the middle of the 640x480 UI canvas.
        if actions.l3_pressed {
            self.cursor = [320.0, 240.0];
            actions.cursor_moved = Some(self.cursor);
        } else if left != [0.0, 0.0] {
            let speed_scale = f32::from(self.config.cursor_speed.clamp(50, 300)) / 100.0;
            let magnetism = if self.config.magnetism && hovering_interactive {
                CURSOR_MAGNETISM_FACTOR
            } else {
                1.0
            };
            let px_per_sec = CURSOR_BASE_SPEED_PX_PER_SEC * speed_scale * magnetism;
            let next_x = (self.cursor[0] + left[0] * px_per_sec * dt).clamp(0.0, 639.5);
            // Stick +y is up, UI +y is down.
            let next_y = (self.cursor[1] - left[1] * px_per_sec * dt).clamp(0.0, 479.5);
            if (next_x - self.cursor[0]).abs() > 1e-4 || (next_y - self.cursor[1]).abs() > 1e-4 {
                self.cursor = [next_x, next_y];
                actions.cursor_moved = Some(self.cursor);
            }
        } else if just_activated {
            // Ensure the software cursor and hover target sync immediately on wake.
            actions.cursor_moved = Some(self.cursor);
        }

        // Right stick scrolls lists in menu/modal screens, or pans the 3D city camera.
        if allow_right_stick_scroll {
            if right[1].abs() > 0.0 {
                self.scroll_accum += -right[1] * dt * 10.0;
                let ready = self
                    .last_scroll_emit
                    .is_none_or(|t| now.saturating_duration_since(t) >= SCROLL_REPEAT_INTERVAL);
                if ready && self.scroll_accum.abs() >= 1.0 {
                    let step = self.scroll_accum.signum() as i32;
                    self.scroll_accum -= step as f32;
                    self.last_scroll_emit = Some(now);
                    actions.scroll_steps += step;
                }
            } else {
                self.scroll_accum = 0.0;
            }
        } else {
            let cam_scale = f32::from(self.config.camera_speed.clamp(50, 200)) / 100.0;
            let orbit = (if b.rb { 1.0 } else { 0.0 }) - (if b.lb { 1.0 } else { 0.0 });
            let zoom = rt - lt;
            actions.camera = CameraAxes {
                pan_x: right[0] * cam_scale,
                pan_y: right[1] * cam_scale,
                orbit_x: orbit * cam_scale,
                zoom: zoom * cam_scale,
            };
        }

        self.prev_buttons = b;
        actions
    }
}

/// Convert a logical `640x480` virtual cursor point back into physical window pixels
/// so all existing mouse/UI/city picking paths work identically across every `FrameLayout`.
pub fn logical_to_window_pixels(
    logical: [f32; 2],
    window_size: [u32; 2],
    layout: crate::render_settings::FrameLayout,
) -> Option<[f64; 2]> {
    let [x, y, width, height] = crate::present::ui_rect(window_size, layout);
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let px = f64::from(x) + f64::from(logical[0]) * f64::from(width) / 640.0;
    let py = f64::from(y) + f64::from(logical[1]) * f64::from(height) / 480.0;
    Some([px, py])
}

fn sanitize_device_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Game Controller".into()
    } else if trimmed.len() > 36 {
        format!("{}...", &trimmed[..33])
    } else {
        trimmed.to_owned()
    }
}

// ---------------------------------------------------------------------------
// Platform Backends
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod platform {
    use super::{Buttons, RawSnapshot};
    use objc2_game_controller::{GCController, GCDevice};
    use std::time::Instant;

    pub struct PlatformBackend;

    impl PlatformBackend {
        pub fn new() -> Self {
            // Keep initialization completely lazy until the first `poll()`
            // inside the active AppKit run loop (and avoid macOS 11.3-only
            // selectors like `setShouldMonitorBackgroundEvents`; background
            // monitoring already defaults to NO and `GamepadController::poll`
            // gates on window focus).
            Self
        }

        pub fn poll(&mut self, _now: Instant) -> RawSnapshot {
            unsafe {
                let selected = GCController::current()
                    .filter(|c| c.extendedGamepad().is_some())
                    .or_else(|| {
                        let list = GCController::controllers();
                        let count = list.count();
                        for idx in 0..count {
                            let candidate = list.objectAtIndex(idx);
                            if candidate.extendedGamepad().is_some() {
                                return Some(candidate);
                            }
                        }
                        None
                    });
                let Some(controller) = selected else {
                    return RawSnapshot::default();
                };
                let Some(pad) = controller.extendedGamepad() else {
                    return RawSnapshot::default();
                };
                let name = controller
                    .vendorName()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "Game Controller".into());
                let left = pad.leftThumbstick();
                let right = pad.rightThumbstick();
                let dpad = pad.dpad();
                RawSnapshot {
                    connected: true,
                    name,
                    left_x: left.xAxis().value(),
                    left_y: left.yAxis().value(),
                    right_x: right.xAxis().value(),
                    right_y: right.yAxis().value(),
                    left_trigger: pad.leftTrigger().value(),
                    right_trigger: pad.rightTrigger().value(),
                    buttons: Buttons {
                        a: pad.buttonA().isPressed(),
                        b: pad.buttonB().isPressed(),
                        x: pad.buttonX().isPressed(),
                        y: pad.buttonY().isPressed(),
                        lb: pad.leftShoulder().isPressed(),
                        rb: pad.rightShoulder().isPressed(),
                        view: pad.buttonOptions().is_some_and(|button| button.isPressed()),
                        start: pad.buttonMenu().isPressed(),
                        l3: pad
                            .leftThumbstickButton()
                            .is_some_and(|button| button.isPressed()),
                        r3: pad
                            .rightThumbstickButton()
                            .is_some_and(|button| button.isPressed()),
                        dpad_up: dpad.up().isPressed(),
                        dpad_down: dpad.down().isPressed(),
                        dpad_left: dpad.left().isPressed(),
                        dpad_right: dpad.right().isPressed(),
                    },
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::{Buttons, RawSnapshot};
    use std::time::Instant;
    use windows_sys::Win32::UI::Input::XboxController::{
        XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK, XINPUT_GAMEPAD_DPAD_DOWN,
        XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_DPAD_UP,
        XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_LEFT_THUMB, XINPUT_GAMEPAD_RIGHT_SHOULDER,
        XINPUT_GAMEPAD_RIGHT_THUMB, XINPUT_GAMEPAD_START, XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y,
        XINPUT_STATE, XInputGetState,
    };

    pub struct PlatformBackend {
        active_slot: Option<u32>,
    }

    impl PlatformBackend {
        pub fn new() -> Self {
            Self { active_slot: None }
        }

        pub fn poll(&mut self, _now: Instant) -> RawSnapshot {
            let mut order = [0u32, 1, 2, 3];
            if let Some(slot) = self.active_slot
                && slot < 4
            {
                order.swap(0, slot as usize);
            }
            for slot in order {
                let mut state = XINPUT_STATE::default();
                let status = unsafe { XInputGetState(slot, &mut state) };
                if status == 0 {
                    self.active_slot = Some(slot);
                    let gp = state.Gamepad;
                    let w = gp.wButtons;
                    let norm_i16 = |v: i16| (f32::from(v) / 32767.0).clamp(-1.0, 1.0);
                    return RawSnapshot {
                        connected: true,
                        name: if slot == 0 {
                            "Xbox Controller".into()
                        } else {
                            format!("Xbox Controller ({})", slot + 1)
                        },
                        left_x: norm_i16(gp.sThumbLX),
                        left_y: norm_i16(gp.sThumbLY),
                        right_x: norm_i16(gp.sThumbRX),
                        right_y: norm_i16(gp.sThumbRY),
                        left_trigger: f32::from(gp.bLeftTrigger) / 255.0,
                        right_trigger: f32::from(gp.bRightTrigger) / 255.0,
                        buttons: Buttons {
                            a: w & XINPUT_GAMEPAD_A != 0,
                            b: w & XINPUT_GAMEPAD_B != 0,
                            x: w & XINPUT_GAMEPAD_X != 0,
                            y: w & XINPUT_GAMEPAD_Y != 0,
                            lb: w & XINPUT_GAMEPAD_LEFT_SHOULDER != 0,
                            rb: w & XINPUT_GAMEPAD_RIGHT_SHOULDER != 0,
                            view: w & XINPUT_GAMEPAD_BACK != 0,
                            start: w & XINPUT_GAMEPAD_START != 0,
                            l3: w & XINPUT_GAMEPAD_LEFT_THUMB != 0,
                            r3: w & XINPUT_GAMEPAD_RIGHT_THUMB != 0,
                            dpad_up: w & XINPUT_GAMEPAD_DPAD_UP != 0,
                            dpad_down: w & XINPUT_GAMEPAD_DPAD_DOWN != 0,
                            dpad_left: w & XINPUT_GAMEPAD_DPAD_LEFT != 0,
                            dpad_right: w & XINPUT_GAMEPAD_DPAD_RIGHT != 0,
                        },
                    };
                }
            }
            self.active_slot = None;
            RawSnapshot::default()
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::{Buttons, RawSnapshot};
    use std::{
        ffi::CString,
        os::fd::{AsRawFd, FromRawFd, OwnedFd},
        time::{Duration, Instant},
    };

    const RESCAN_INTERVAL: Duration = Duration::from_millis(1500);
    const MAX_EVENT_NODES: usize = 64;

    const EV_KEY: u32 = 0x01;
    const EV_ABS: u32 = 0x03;

    const KEY_MAX: usize = 0x2ff;
    const KEY_BYTES: usize = (KEY_MAX + 8) / 8;
    const ABS_MAX: usize = 0x3f;
    const ABS_BYTES: usize = (ABS_MAX + 8) / 8;

    const KEY_BACK: usize = 0x9e;

    const BTN_SOUTH: usize = 0x130;
    const BTN_EAST: usize = 0x131;
    const BTN_NORTH: usize = 0x133;
    const BTN_WEST: usize = 0x134;
    const BTN_TL: usize = 0x136;
    const BTN_TR: usize = 0x137;
    const BTN_TL2: usize = 0x138;
    const BTN_TR2: usize = 0x139;
    const BTN_SELECT: usize = 0x13a;
    const BTN_START: usize = 0x13b;
    const BTN_THUMBL: usize = 0x13d;
    const BTN_THUMBR: usize = 0x13e;
    const BTN_DPAD_UP: usize = 0x220;
    const BTN_DPAD_DOWN: usize = 0x221;
    const BTN_DPAD_LEFT: usize = 0x222;
    const BTN_DPAD_RIGHT: usize = 0x223;

    const ABS_X: u32 = 0x00;
    const ABS_Y: u32 = 0x01;
    const ABS_Z: u32 = 0x02;
    const ABS_RX: u32 = 0x03;
    const ABS_RY: u32 = 0x04;
    const ABS_RZ: u32 = 0x05;
    const ABS_GAS: u32 = 0x09;
    const ABS_BRAKE: u32 = 0x0a;
    const ABS_HAT0X: u32 = 0x10;
    const ABS_HAT0Y: u32 = 0x11;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct InputAbsInfo {
        value: i32,
        minimum: i32,
        maximum: i32,
        fuzz: i32,
        flat: i32,
        resolution: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct InputEvent {
        time: libc::timeval,
        type_: u16,
        code: u16,
        value: i32,
    }

    const fn ioc_read(nr: u32, size: usize) -> libc::Ioctl {
        // Linux generic _IOC(_IOC_READ=2, 'E'=0x45, nr, size)
        ((2u32 << 30) | ((size as u32) << 16) | ((b'E' as u32) << 8) | nr) as libc::Ioctl
    }

    fn test_bit(bits: &[u8], code: usize) -> bool {
        let byte = code / 8;
        let mask = 1u8 << (code % 8);
        bits.get(byte).is_some_and(|b| b & mask != 0)
    }

    fn normalize_signed(info: InputAbsInfo) -> f32 {
        let span = f64::from(info.maximum) - f64::from(info.minimum);
        if span <= 0.0 {
            return 0.0;
        }
        let center = (f64::from(info.maximum) + f64::from(info.minimum)) * 0.5;
        let half = span * 0.5;
        ((f64::from(info.value) - center) / half).clamp(-1.0, 1.0) as f32
    }

    fn normalize_trigger(info: InputAbsInfo) -> f32 {
        let span = f64::from(info.maximum) - f64::from(info.minimum);
        if span <= 0.0 {
            return 0.0;
        }
        ((f64::from(info.value) - f64::from(info.minimum)) / span).clamp(0.0, 1.0) as f32
    }

    struct EvdevDevice {
        fd: OwnedFd,
        name: String,
        has_abs: [u8; ABS_BYTES],
    }

    impl EvdevDevice {
        fn try_open(index: usize) -> Option<Self> {
            let path = CString::new(format!("/dev/input/event{index}")).ok()?;
            let raw = unsafe {
                libc::open(
                    path.as_ptr(),
                    libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC,
                )
            };
            if raw < 0 {
                return None;
            }
            let fd = unsafe { OwnedFd::from_raw_fd(raw) };

            let mut key_bits = [0u8; KEY_BYTES];
            let key_ok = unsafe {
                libc::ioctl(
                    fd.as_raw_fd(),
                    ioc_read(0x20 + EV_KEY, key_bits.len()),
                    key_bits.as_mut_ptr(),
                )
            };
            if key_ok < 0 || !test_bit(&key_bits, BTN_SOUTH) {
                return None;
            }

            let mut abs_bits = [0u8; ABS_BYTES];
            let abs_ok = unsafe {
                libc::ioctl(
                    fd.as_raw_fd(),
                    ioc_read(0x20 + EV_ABS, abs_bits.len()),
                    abs_bits.as_mut_ptr(),
                )
            };
            if abs_ok < 0
                || !test_bit(&abs_bits, ABS_X as usize)
                || !test_bit(&abs_bits, ABS_Y as usize)
            {
                return None;
            }

            let mut name_buf = [0u8; 128];
            let name_len = unsafe {
                libc::ioctl(
                    fd.as_raw_fd(),
                    ioc_read(0x06, name_buf.len()),
                    name_buf.as_mut_ptr(),
                )
            };
            let name = if name_len > 0 {
                let end = name_buf
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(name_buf.len());
                String::from_utf8_lossy(&name_buf[..end]).into_owned()
            } else {
                "Game Controller".into()
            };

            Some(Self {
                fd,
                name,
                has_abs: abs_bits,
            })
        }

        fn read_abs(&self, axis: u32) -> Option<InputAbsInfo> {
            if !test_bit(&self.has_abs, axis as usize) {
                return None;
            }
            let mut info = InputAbsInfo::default();
            let rc = unsafe {
                libc::ioctl(
                    self.fd.as_raw_fd(),
                    ioc_read(0x40 + axis, std::mem::size_of::<InputAbsInfo>()),
                    &mut info as *mut InputAbsInfo,
                )
            };
            (rc >= 0).then_some(info)
        }

        fn poll(&self) -> Option<RawSnapshot> {
            // Drain pending kernel events non-blockingly to detect disconnect.
            let mut events = [InputEvent {
                time: libc::timeval {
                    tv_sec: 0,
                    tv_usec: 0,
                },
                type_: 0,
                code: 0,
                value: 0,
            }; 32];
            loop {
                let rc = unsafe {
                    libc::read(
                        self.fd.as_raw_fd(),
                        events.as_mut_ptr().cast(),
                        std::mem::size_of_val(&events),
                    )
                };
                if rc > 0 {
                    continue;
                }
                if rc == 0 {
                    return None;
                }
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                if err.kind() == std::io::ErrorKind::WouldBlock {
                    break;
                }
                return None;
            }

            let mut keys = [0u8; KEY_BYTES];
            let rc = unsafe {
                libc::ioctl(
                    self.fd.as_raw_fd(),
                    ioc_read(0x18, keys.len()),
                    keys.as_mut_ptr(),
                )
            };
            if rc < 0 {
                return None;
            }

            let left_x = self.read_abs(ABS_X).map_or(0.0, normalize_signed);
            // Linux evdev ABS_Y/ABS_RY are negative=up; negate so +1.0 = up.
            let left_y = self.read_abs(ABS_Y).map_or(0.0, |i| -normalize_signed(i));
            // Stock Linux `hid-generic` Bluetooth Xbox controllers report right stick
            // on ABS_Z/ABS_RZ (without ABS_RX/ABS_RY) and triggers on ABS_BRAKE/ABS_GAS.
            let hid_generic_bt = !test_bit(&self.has_abs, ABS_RX as usize)
                && !test_bit(&self.has_abs, ABS_RY as usize)
                && (test_bit(&self.has_abs, ABS_BRAKE as usize)
                    || test_bit(&self.has_abs, ABS_GAS as usize));
            let (right_x, right_y, left_trigger, right_trigger) = if hid_generic_bt {
                let rx = self.read_abs(ABS_Z).map_or(0.0, normalize_signed);
                let ry = self.read_abs(ABS_RZ).map_or(0.0, |i| -normalize_signed(i));
                let lt = self
                    .read_abs(ABS_BRAKE)
                    .map(normalize_trigger)
                    .unwrap_or_else(|| if test_bit(&keys, BTN_TL2) { 1.0 } else { 0.0 });
                let rt = self
                    .read_abs(ABS_GAS)
                    .map(normalize_trigger)
                    .unwrap_or_else(|| if test_bit(&keys, BTN_TR2) { 1.0 } else { 0.0 });
                (rx, ry, lt, rt)
            } else {
                let rx = self.read_abs(ABS_RX).map_or(0.0, normalize_signed);
                let ry = self.read_abs(ABS_RY).map_or(0.0, |i| -normalize_signed(i));
                let lt = self
                    .read_abs(ABS_Z)
                    .map(normalize_trigger)
                    .unwrap_or_else(|| if test_bit(&keys, BTN_TL2) { 1.0 } else { 0.0 });
                let rt = self
                    .read_abs(ABS_RZ)
                    .map(normalize_trigger)
                    .unwrap_or_else(|| if test_bit(&keys, BTN_TR2) { 1.0 } else { 0.0 });
                (rx, ry, lt, rt)
            };
            let hat_x = self.read_abs(ABS_HAT0X).map_or(0, |i| i.value);
            let hat_y = self.read_abs(ABS_HAT0Y).map_or(0, |i| i.value);

            Some(RawSnapshot {
                connected: true,
                name: self.name.clone(),
                left_x,
                left_y,
                right_x,
                right_y,
                left_trigger,
                right_trigger,
                buttons: Buttons {
                    a: test_bit(&keys, BTN_SOUTH),
                    b: test_bit(&keys, BTN_EAST),
                    x: test_bit(&keys, BTN_NORTH),
                    y: test_bit(&keys, BTN_WEST),
                    lb: test_bit(&keys, BTN_TL),
                    rb: test_bit(&keys, BTN_TR),
                    view: test_bit(&keys, BTN_SELECT) || test_bit(&keys, KEY_BACK),
                    start: test_bit(&keys, BTN_START),
                    l3: test_bit(&keys, BTN_THUMBL),
                    r3: test_bit(&keys, BTN_THUMBR),
                    dpad_up: hat_y < 0 || test_bit(&keys, BTN_DPAD_UP),
                    dpad_down: hat_y > 0 || test_bit(&keys, BTN_DPAD_DOWN),
                    dpad_left: hat_x < 0 || test_bit(&keys, BTN_DPAD_LEFT),
                    dpad_right: hat_x > 0 || test_bit(&keys, BTN_DPAD_RIGHT),
                },
            })
        }
    }

    pub struct PlatformBackend {
        device: Option<EvdevDevice>,
        last_scan: Option<Instant>,
    }

    impl PlatformBackend {
        pub fn new() -> Self {
            Self {
                device: None,
                last_scan: None,
            }
        }

        pub fn poll(&mut self, now: Instant) -> RawSnapshot {
            if let Some(dev) = &self.device {
                if let Some(snap) = dev.poll() {
                    return snap;
                }
                self.device = None;
                self.last_scan = Some(now);
                return RawSnapshot::default();
            }
            if self
                .last_scan
                .is_some_and(|t| now.saturating_duration_since(t) < RESCAN_INTERVAL)
            {
                return RawSnapshot::default();
            }
            self.last_scan = Some(now);
            for index in 0..MAX_EVENT_NODES {
                if let Some(dev) = EvdevDevice::try_open(index) {
                    let snap = dev.poll().unwrap_or_default();
                    self.device = Some(dev);
                    return snap;
                }
            }
            RawSnapshot::default()
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod platform {
    use super::RawSnapshot;
    use std::time::Instant;

    pub struct PlatformBackend;

    impl PlatformBackend {
        pub fn new() -> Self {
            Self
        }

        pub fn poll(&mut self, _now: Instant) -> RawSnapshot {
            RawSnapshot::default()
        }
    }
}

use platform::PlatformBackend;

#[cfg(test)]
mod tests {
    use super::*;

    fn connected_snapshot() -> RawSnapshot {
        RawSnapshot {
            connected: true,
            name: "Xbox Wireless Controller".into(),
            ..Default::default()
        }
    }

    #[test]
    fn deadzone_and_curve_reject_noise_and_scale_smoothly() {
        assert_eq!(shape_stick(0.05, -0.05, STICK_DEADZONE), [0.0, 0.0]);
        assert_eq!(shape_stick(f32::NAN, 0.5, STICK_DEADZONE), [0.0, 0.0]);
        let [mx, my] = shape_stick(0.5, 0.0, STICK_DEADZONE);
        assert!(mx > 0.0 && mx < 0.5 && my == 0.0, "{mx}, {my}");
        let [fx, fy] = shape_stick(1.0, 0.0, STICK_DEADZONE);
        assert!((fx - 1.0).abs() < 1e-5 && fy.abs() < 1e-5);
        assert_eq!(shape_trigger(0.05, TRIGGER_DEADZONE), 0.0);
        assert!((shape_trigger(1.0, TRIGGER_DEADZONE) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn virtual_cursor_respects_speed_magnetism_and_canvas_bounds() {
        let t0 = Instant::now();
        let mut pad = GamepadController::new(Config::default());
        let mut snap = connected_snapshot();
        snap.left_x = 1.0;

        let a1 = pad.step_snapshot(snap.clone(), t0, false, false);
        assert!(pad.active());
        assert_eq!(pad.device_name(), Some("Xbox Wireless Controller"));
        let moved_free = a1.cursor_moved.unwrap()[0] - 320.0;
        assert!(moved_free > 1.0);

        // With magnetism active over an interactive control, movement slows to 42%.
        pad.set_cursor([320.0, 240.0]);
        let t1 = t0 + Duration::from_millis(16);
        let a2 = pad.step_snapshot(snap.clone(), t1, true, false);
        let moved_mag = a2.cursor_moved.unwrap()[0] - 320.0;
        assert!(
            moved_mag > 0.0 && moved_mag < moved_free * 0.55,
            "free={moved_free} mag={moved_mag}"
        );

        // L3 recenters cursor immediately.
        let mut center = connected_snapshot();
        center.buttons.l3 = true;
        let a3 = pad.step_snapshot(center, t1 + Duration::from_millis(16), false, false);
        assert_eq!(a3.cursor_moved, Some([320.0, 240.0]));
    }

    #[test]
    fn seamless_switching_between_controller_and_mouse_keyboard() {
        let t0 = Instant::now();
        let mut pad = GamepadController::new(Config::default());
        assert!(!pad.active());

        let mut snap = connected_snapshot();
        snap.buttons.a = true;
        let actions = pad.step_snapshot(snap, t0, false, false);
        assert!(pad.active());
        assert!(actions.a_pressed);
        assert_eq!(actions.left_button, Some(true));

        // Real mouse movement yields controller mode and syncs the cursor position.
        pad.notify_mouse_activity(Some([120.0, 90.0]));
        assert!(!pad.active());
        assert_eq!(pad.cursor(), [120.0, 90.0]);

        // Idle controller polling stays inactive.
        let idle = pad.step_snapshot(
            connected_snapshot(),
            t0 + Duration::from_millis(16),
            false,
            false,
        );
        assert!(!pad.active());
        assert!(idle.a_released);
        assert_eq!(idle.left_button, Some(false));
    }

    #[test]
    fn dpad_repeats_after_initial_delay_and_stops_on_release() {
        let t0 = Instant::now();
        let mut pad = GamepadController::new(Config::default());
        let mut held = connected_snapshot();
        held.buttons.dpad_down = true;

        assert!(pad.step_snapshot(held.clone(), t0, false, false).dpad.down);
        assert!(
            !pad.step_snapshot(held.clone(), t0 + Duration::from_millis(100), false, false)
                .dpad
                .down
        );
        assert!(
            pad.step_snapshot(held.clone(), t0 + Duration::from_millis(360), false, false)
                .dpad
                .down
        );
        assert!(
            !pad.step_snapshot(held.clone(), t0 + Duration::from_millis(400), false, false)
                .dpad
                .down
        );
        assert!(
            pad.step_snapshot(held, t0 + Duration::from_millis(480), false, false)
                .dpad
                .down
        );
        assert!(
            !pad.step_snapshot(
                connected_snapshot(),
                t0 + Duration::from_millis(500),
                false,
                false
            )
            .dpad
            .down
        );
    }

    #[test]
    fn analog_camera_axes_map_right_stick_shoulders_and_triggers() {
        let t0 = Instant::now();
        let mut pad = GamepadController::new(Config::default());
        let mut snap = connected_snapshot();
        snap.right_x = 1.0;
        snap.right_y = -1.0;
        snap.buttons.rb = true;
        snap.right_trigger = 1.0;

        let actions = pad.step_snapshot(snap, t0, false, false);
        let diag = std::f32::consts::FRAC_1_SQRT_2;
        assert!((actions.camera.pan_x - diag).abs() < 1e-5);
        assert!((actions.camera.pan_y + diag).abs() < 1e-5);
        assert!((actions.camera.orbit_x - 1.0).abs() < 1e-5);
        assert!((actions.camera.zoom - 1.0).abs() < 1e-5);
    }

    #[test]
    fn logical_to_window_pixels_round_trips_across_layouts() {
        use crate::render_settings::FrameLayout;
        for layout in [
            FrameLayout::Stretch,
            FrameLayout::Pillarbox,
            FrameLayout::Aspect,
            FrameLayout::Widescreen,
            FrameLayout::Integer,
        ] {
            let win = [1920, 1080];
            let pt = logical_to_window_pixels([320.0, 240.0], win, layout).unwrap();
            assert!((pt[0] - 960.0).abs() < 1.5, "{layout:?}: {pt:?}");
            assert!((pt[1] - 540.0).abs() < 1.5, "{layout:?}: {pt:?}");
        }
    }
}

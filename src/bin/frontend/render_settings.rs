//! Opt-in engine settings; legacy engine.ini is a read-only fallback.
//!
//! Values use lowercase names: `preset = original|enhanced|custom`,
//! `frame_layout = stretch|pillarbox|aspect|widescreen|integer` (Original defaults to stretch;
//! Enhanced defaults to widescreen),
//! `render_scale = native|fixed|0.5..=2.0` (Original and Enhanced default to native: the world is
//! rasterised at the window's own size like the original; `fixed` is the engine's 1280x960 target),
//! `msaa = 1|2|4|8`,
//! `post_aa = off|fxaa`, `anisotropy = 1|2|4|8|16` (integer bounds clamp to 1..=16),
//! `present_filter = linear|nearest|sharp-bilinear`, `ui_filter = original|mmpx2x`,
//! `draw_distance_scale = 1.0..=2.0`, `texture_overrides = true|false`, `fog = true|false`,
//! `turbo_speed = true|false`, `modern_camera = true|false`, `show_fps_overlay = true|false`,
//! `master_volume = 0..=100`, `music_volume = 0..=100`, `sfx_volume = 0..=100`,
//! `audio_muted = true|false`, `camera_speed = 50..=200`, `edge_scroll = true|false`,
//! `fps_cap = vsync|60|120|unlimited`, `skip_splash = true|false` (start at the 3D intro, past the
//! startup logos), `smooth_animations = true|false` (Original: off; Enhanced: on).
//! The last preset in a file selects its base; other keys override that base.
use std::{fmt, fs, path::Path};

#[path = "render_settings/storage.rs"]
pub mod storage;

macro_rules! named_values {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($variant),+ }
        impl $name {
            fn parse(value: &str) -> Option<Self> {
                match value { $($text => Some(Self::$variant),)+ _ => None }
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(match self { $(Self::$variant => $text),+ })
            }
        }
    };
}
named_values!(WindowMode { Windowed => "windowed", Borderless => "borderless" });
named_values!(Preset { Original => "original", Enhanced => "enhanced", Custom => "custom" });
named_values!(FrameLayout {
    Stretch => "stretch",
    Pillarbox => "pillarbox",
    Aspect => "aspect",
    Widescreen => "widescreen",
    Integer => "integer",
});
impl FrameLayout {
    /// True when the 3D world renders at the window's true aspect ratio (Hor+)
    /// while the 4:3 UI canvas stays centred and undistorted.
    pub fn preserves_ui_aspect_over_world(self) -> bool {
        matches!(self, Self::Aspect | Self::Widescreen)
    }
}
named_values!(PostAa { Off => "off", Fxaa => "fxaa" });
named_values!(PresentFilter { Linear => "linear", Nearest => "nearest", SharpBilinear => "sharp-bilinear" });
named_values!(UiFilter { Original => "original", Mmpx2x => "mmpx2x" });
named_values!(FpsCap {
    Vsync => "vsync",
    Cap60 => "60",
    Cap120 => "120",
    Unlimited => "unlimited",
});
named_values!(ControllerHintsMode {
    FirstUse => "first_use",
    Brief => "brief",
    Always => "always",
    Off => "off",
});
impl FpsCap {
    /// Target frame interval for software pacing (`Cap60` / `Cap120`), or `None`
    /// when VSync or uncapped presentation controls the frame cadence.
    pub fn frame_interval(self) -> Option<std::time::Duration> {
        match self {
            Self::Vsync | Self::Unlimited => None,
            Self::Cap60 => Some(std::time::Duration::from_nanos(1_000_000_000 / 60)),
            Self::Cap120 => Some(std::time::Duration::from_nanos(1_000_000_000 / 120)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RenderScale {
    Fixed,
    Factor(f32),
    Native,
}
impl fmt::Display for RenderScale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixed => f.write_str("fixed"),
            Self::Native => f.write_str("native"),
            Self::Factor(value) => value.fmt(f),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderSettings {
    pub preset: Preset,
    /// None retains the existing 960x720 logical-pixel window default.
    pub window_size: Option<(u32, u32)>,
    pub window_mode: WindowMode,
    pub render_scale: RenderScale,
    pub frame_layout: FrameLayout,
    /// Requested world samples; unsupported color/depth/resolve counts use 1.
    pub msaa: u8,
    /// Post-process the world before drawing UI and overlays.
    pub post_aa: PostAa,
    /// World textures with mipmaps; values above 1 also force trilinear filtering.
    pub anisotropy: u8,
    pub present_filter: PresentFilter,
    /// CPU-side UI atlas and cursor magnification, applied before upload.
    pub ui_filter: UiFilter,
    /// Far visibility and fog distances, on top of the in-game slider.
    pub draw_distance_scale: f32,
    /// Load player-local PNG replacements during GPU texture upload.
    pub texture_overrides: bool,
    /// Distance fog in city scenes, including menu and result flybys.
    pub fog: bool,
    /// Opt-in single-player 8x/16x fast-forward speed stepping (capped at 4x in multiplayer).
    pub turbo_speed: bool,
    /// Opt-in modern camera controls (WASD pan, middle-mouse drag orbit/pan, mouse wheel zoom).
    pub modern_camera: bool,
    /// Optional corner FPS and frame-time HUD (OFF by default).
    pub show_fps_overlay: bool,
    /// Master engine audio volume percentage (`0..=100`, default `100`).
    pub master_volume: u8,
    /// Music engine mixer volume percentage (`0..=100`, default `100`).
    pub music_volume: u8,
    /// Sound effects engine mixer volume percentage (`0..=100`, default `100`).
    pub sfx_volume: u8,
    /// Quick-mute toggle for all frontend audio (OFF by default).
    pub audio_muted: bool,
    /// Opt-in Modern Camera pan/orbit/zoom sensitivity percentage (`50..=200`, default `100`).
    pub camera_speed: u8,
    /// Screen-edge camera panning toggle when Modern Camera is active (ON by default).
    pub edge_scroll: bool,
    /// Frame pacing & surface presentation policy (`Vsync` by default).
    pub fps_cap: FpsCap,
    /// Start at the 3D intro, past the publisher movie and logo screens (OFF by
    /// default, which keeps the original start-up sequence).
    pub skip_splash: bool,
    /// Visual-only sub-tick interpolation of the 25 Hz city animations (pedestrians,
    /// selection corners, ownership arrow, trains and aircraft) at the display rate.
    /// Off in Original (exact 25 Hz steps), on in Enhanced; never changes the simulation.
    pub smooth_animations: bool,
    /// Enable native gamepad / Xbox / Steam Deck controller support (ON by default;
    /// strict no-op when no controller is connected or moved).
    pub controller_enabled: bool,
    /// Visibility policy for the on-screen controller button hint bar
    /// (`FirstUse` shows briefly once per screen context, `Brief`, `Always`, or `Off`).
    pub controller_hints: ControllerHintsMode,
    /// Persisted bitmask of screen contexts already shown once in `FirstUse` hint mode.
    pub controller_hints_seen: u8,
    /// Virtual cursor speed percentage when using a controller (`50..=300`, default `100`).
    pub controller_cursor_speed: u16,
    /// Analog camera pan/orbit/zoom speed percentage when using a controller (`50..=200`, default `100`).
    pub controller_camera_speed: u8,
    /// Slow the virtual cursor while hovering interactive UI buttons and controls (ON by default).
    pub controller_magnetism: bool,
}
impl Default for RenderSettings {
    fn default() -> Self {
        Self::original()
    }
}
impl RenderSettings {
    pub fn original() -> Self {
        Self {
            preset: Preset::Original,
            window_size: None,
            window_mode: WindowMode::Windowed,
            render_scale: RenderScale::Native,
            frame_layout: FrameLayout::Stretch,
            msaa: 1,
            post_aa: PostAa::Off,
            anisotropy: 1,
            present_filter: PresentFilter::Linear,
            ui_filter: UiFilter::Original,
            draw_distance_scale: 1.,
            texture_overrides: false,
            fog: true,
            turbo_speed: false,
            modern_camera: false,
            show_fps_overlay: false,
            master_volume: 100,
            music_volume: 100,
            sfx_volume: 100,
            audio_muted: false,
            camera_speed: 100,
            edge_scroll: true,
            fps_cap: FpsCap::Vsync,
            skip_splash: false,
            smooth_animations: false,
            controller_enabled: true,
            controller_hints: ControllerHintsMode::FirstUse,
            controller_hints_seen: 0,
            controller_cursor_speed: 100,
            controller_camera_speed: 100,
            controller_magnetism: true,
        }
    }
    pub fn enhanced() -> Self {
        Self {
            preset: Preset::Enhanced,
            frame_layout: FrameLayout::Widescreen,
            msaa: 4,
            anisotropy: 16,
            present_filter: PresentFilter::SharpBilinear,
            ui_filter: UiFilter::Mmpx2x,
            smooth_animations: true,
            ..Self::original()
        }
    }
    fn from_preset(preset: Preset) -> Self {
        match preset {
            Preset::Enhanced => Self::enhanced(),
            _ => Self {
                preset,
                ..Self::original()
            },
        }
    }
    pub fn load(profile_root: &Path) -> Self {
        let path = profile_root.join("engine.ini");
        match fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::original(),
            Err(error) => {
                eprintln!(
                    "Render settings: cannot read {}: {error}; using Original",
                    path.display()
                );
                Self::original()
            }
        }
    }
    /// Legacy INI representation used for compatibility checks. Custom uses
    /// Original as its base; an unmodified Original has an empty representation.
    pub fn to_ini(&self) -> String {
        if *self == Self::original() {
            return String::new();
        }
        let mut text = format!("preset = {}\n", self.preset);
        for ((key, value), (_, base)) in self
            .values()
            .into_iter()
            .zip(Self::from_preset(self.preset).values())
        {
            if value != base {
                text.push_str(&format!("{key} = {value}\n"));
            }
        }
        text
    }
    /// Only touches engine.ini in the supplied engine profile root. A failed
    /// write leaves the previous file intact and is reported to the caller.
    pub fn save(&self, profile_root: &Path) -> std::io::Result<()> {
        let path = profile_root.join("engine.ini");
        openmt2001::durable_write::source_paths::check(&path)?;
        let text = self.to_ini();
        if text.is_empty() {
            return match openmt2001::durable_write::remove(&path) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                result => result,
            };
        }
        openmt2001::durable_write::write(&path, text.as_bytes())
    }
    pub fn parse(text: &str) -> Self {
        Self::parse_with_warning(text, |message| eprintln!("Render settings: {message}"))
    }
    fn parse_with_warning(text: &str, mut warn: impl FnMut(String)) -> Self {
        let mut entries = Vec::new();
        let mut preset = Preset::Original;
        for (index, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap().trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                warn(format!("line {}: expected key = value", index + 1));
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            if key == "preset" {
                preset = Preset::parse(value).unwrap_or_else(|| {
                    warn(format!("invalid preset {value:?}; using Original"));
                    Preset::Original
                });
            } else {
                entries.push((key, value));
            }
        }
        // A preset is a base, independent of its position in the file.
        let mut settings = Self::from_preset(preset);
        for (key, value) in entries {
            if let Err(error) = settings.set(key, value) {
                warn(error);
            }
        }
        settings
    }
    /// Apply a graphics preset while keeping host-local display/HUD/audio and
    /// camera-feel/frame-pacing preferences.
    pub fn with_preset_preserving_host_prefs(&self, preset: Preset) -> Self {
        let mut next = match preset {
            Preset::Original => Self::original(),
            Preset::Enhanced => Self::enhanced(),
            Preset::Custom => Self {
                preset: Preset::Custom,
                ..self.clone()
            },
        };
        next.window_size = self.window_size;
        next.window_mode = self.window_mode;
        next.show_fps_overlay = self.show_fps_overlay;
        next.master_volume = self.master_volume;
        next.music_volume = self.music_volume;
        next.sfx_volume = self.sfx_volume;
        next.audio_muted = self.audio_muted;
        next.skip_splash = self.skip_splash;
        next.camera_speed = self.camera_speed;
        next.edge_scroll = self.edge_scroll;
        next.fps_cap = self.fps_cap;
        next.controller_enabled = self.controller_enabled;
        next.controller_hints = self.controller_hints;
        next.controller_hints_seen = self.controller_hints_seen;
        next.controller_cursor_speed = self.controller_cursor_speed;
        next.controller_camera_speed = self.controller_camera_speed;
        next.controller_magnetism = self.controller_magnetism;
        next
    }
    /// CLI precedence: file, then the selected preset, then overrides in order.
    pub fn apply_cli(&mut self, preset: Option<&str>, overrides: &[String]) {
        if let Some(value) = preset {
            let target = match value {
                "original" => Preset::Original,
                "enhanced" => Preset::Enhanced,
                _ => {
                    eprintln!("Render settings: invalid CLI preset {value:?}; using Original");
                    Preset::Original
                }
            };
            *self = self.with_preset_preserving_host_prefs(target);
        }
        for entry in overrides {
            let result = match entry.split_once('=') {
                Some((key, value)) => self.set(key.trim(), value.trim()),
                None => Err(format!("invalid override {entry:?}; expected key=value")),
            };
            if let Err(error) = result {
                eprintln!("Render settings: {error}");
            }
        }
    }
    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let original = Self::original();
        // Bad values reset just this field, including when the base is Enhanced.
        macro_rules! assign {
            ($field:ident, $parsed:expr) => {
                match $parsed {
                    Some(parsed) => self.$field = parsed,
                    None => {
                        self.$field = original.$field;
                        return Err(format!("invalid {key}={value:?}; using Original value"));
                    }
                }
            };
        }
        match key {
            "window_size" => match storage::parse_window_size(value) {
                Ok(size) => {
                    self.window_size = size;
                    return Ok(());
                }
                Err(error) => {
                    self.window_size = original.window_size;
                    return Err(error);
                }
            },
            "window_mode" => match WindowMode::parse(value) {
                Some(mode) => {
                    self.window_mode = mode;
                    return Ok(());
                }
                None => {
                    self.window_mode = original.window_mode;
                    return Err(format!("invalid window_mode={value:?}"));
                }
            },
            "frame_layout" => assign!(frame_layout, FrameLayout::parse(value)),
            "render_scale" => assign!(
                render_scale,
                match value {
                    "fixed" => Some(RenderScale::Fixed),
                    "native" => Some(RenderScale::Native),
                    _ => finite_range(value, 0.5, 2.).map(RenderScale::Factor),
                }
            ),
            "msaa" => assign!(
                msaa,
                value.parse().ok().filter(|v| matches!(v, 1 | 2 | 4 | 8))
            ),
            "post_aa" => assign!(post_aa, PostAa::parse(value)),
            "anisotropy" => assign!(
                anisotropy,
                value
                    .parse::<u32>()
                    .ok()
                    .map(|v| v.clamp(1, 16) as u8)
                    .filter(|v| matches!(v, 1 | 2 | 4 | 8 | 16))
            ),
            "present_filter" => assign!(present_filter, PresentFilter::parse(value)),
            "ui_filter" => assign!(ui_filter, UiFilter::parse(value)),
            "draw_distance_scale" => assign!(draw_distance_scale, finite_range(value, 1., 2.)),
            "texture_overrides" => assign!(texture_overrides, value.parse::<bool>().ok()),
            "fog" => assign!(fog, value.parse::<bool>().ok()),
            "turbo_speed" => assign!(turbo_speed, value.parse::<bool>().ok()),
            "modern_camera" => assign!(modern_camera, value.parse::<bool>().ok()),
            "camera_speed" => assign!(
                camera_speed,
                value.parse::<u32>().ok().map(|v| v.clamp(50, 200) as u8)
            ),
            "edge_scroll" => assign!(edge_scroll, value.parse::<bool>().ok()),
            "fps_cap" => assign!(fps_cap, FpsCap::parse(value)),
            "smooth_animations" => assign!(smooth_animations, value.parse::<bool>().ok()),
            "show_fps_overlay" => match value.parse::<bool>().ok() {
                Some(show) => {
                    self.show_fps_overlay = show;
                    return Ok(());
                }
                None => {
                    self.show_fps_overlay = original.show_fps_overlay;
                    return Err(format!("invalid show_fps_overlay={value:?}"));
                }
            },
            "master_volume" => match value.parse::<u32>().ok().map(|v| v.clamp(0, 100) as u8) {
                Some(level) => {
                    self.master_volume = level;
                    return Ok(());
                }
                None => {
                    self.master_volume = original.master_volume;
                    return Err(format!("invalid master_volume={value:?}"));
                }
            },
            "music_volume" => match value.parse::<u32>().ok().map(|v| v.clamp(0, 100) as u8) {
                Some(level) => {
                    self.music_volume = level;
                    return Ok(());
                }
                None => {
                    self.music_volume = original.music_volume;
                    return Err(format!("invalid music_volume={value:?}"));
                }
            },
            "sfx_volume" => match value.parse::<u32>().ok().map(|v| v.clamp(0, 100) as u8) {
                Some(level) => {
                    self.sfx_volume = level;
                    return Ok(());
                }
                None => {
                    self.sfx_volume = original.sfx_volume;
                    return Err(format!("invalid sfx_volume={value:?}"));
                }
            },
            "skip_splash" => match value.parse::<bool>().ok() {
                Some(skip) => {
                    self.skip_splash = skip;
                    return Ok(());
                }
                None => {
                    self.skip_splash = original.skip_splash;
                    return Err(format!("invalid skip_splash={value:?}"));
                }
            },
            "audio_muted" => match value.parse::<bool>().ok() {
                Some(muted) => {
                    self.audio_muted = muted;
                    return Ok(());
                }
                None => {
                    self.audio_muted = original.audio_muted;
                    return Err(format!("invalid audio_muted={value:?}"));
                }
            },
            "controller_enabled" => match value.parse::<bool>().ok() {
                Some(enabled) => {
                    self.controller_enabled = enabled;
                    return Ok(());
                }
                None => {
                    self.controller_enabled = original.controller_enabled;
                    return Err(format!("invalid controller_enabled={value:?}"));
                }
            },
            "controller_hints" => {
                // Accept legacy "auto" (v0.1.1 default) seamlessly as FirstUse.
                let parsed = if value.eq_ignore_ascii_case("auto") {
                    Some(ControllerHintsMode::FirstUse)
                } else {
                    ControllerHintsMode::parse(value)
                };
                match parsed {
                    Some(mode) => {
                        self.controller_hints = mode;
                        return Ok(());
                    }
                    None => {
                        self.controller_hints = original.controller_hints;
                        return Err(format!("invalid controller_hints={value:?}"));
                    }
                }
            }
            "controller_hints_seen" => match value.parse::<u8>() {
                Ok(mask) => {
                    self.controller_hints_seen = mask;
                    return Ok(());
                }
                Err(_) => {
                    self.controller_hints_seen = original.controller_hints_seen;
                    return Err(format!("invalid controller_hints_seen={value:?}"));
                }
            },
            "controller_cursor_speed" => {
                match value.parse::<u32>().ok().map(|v| v.clamp(50, 300) as u16) {
                    Some(speed) => {
                        self.controller_cursor_speed = speed;
                        return Ok(());
                    }
                    None => {
                        self.controller_cursor_speed = original.controller_cursor_speed;
                        return Err(format!("invalid controller_cursor_speed={value:?}"));
                    }
                }
            }
            "controller_camera_speed" => {
                match value.parse::<u32>().ok().map(|v| v.clamp(50, 200) as u8) {
                    Some(speed) => {
                        self.controller_camera_speed = speed;
                        return Ok(());
                    }
                    None => {
                        self.controller_camera_speed = original.controller_camera_speed;
                        return Err(format!("invalid controller_camera_speed={value:?}"));
                    }
                }
            }
            "controller_magnetism" => match value.parse::<bool>().ok() {
                Some(enabled) => {
                    self.controller_magnetism = enabled;
                    return Ok(());
                }
                None => {
                    self.controller_magnetism = original.controller_magnetism;
                    return Err(format!("invalid controller_magnetism={value:?}"));
                }
            },
            _ => return Err(format!("unknown key {key:?}; ignored")),
        }
        self.preset = Preset::Custom;
        Ok(())
    }
    fn values(&self) -> [(&'static str, String); 30] {
        [
            ("render_scale", self.render_scale.to_string()),
            ("msaa", self.msaa.to_string()),
            ("post_aa", self.post_aa.to_string()),
            ("anisotropy", self.anisotropy.to_string()),
            ("present_filter", self.present_filter.to_string()),
            ("ui_filter", self.ui_filter.to_string()),
            ("draw_distance_scale", self.draw_distance_scale.to_string()),
            ("texture_overrides", self.texture_overrides.to_string()),
            ("frame_layout", self.frame_layout.to_string()),
            ("fog", self.fog.to_string()),
            ("window_size", storage::window_size_text(self.window_size)),
            ("window_mode", self.window_mode.to_string()),
            ("turbo_speed", self.turbo_speed.to_string()),
            ("modern_camera", self.modern_camera.to_string()),
            ("show_fps_overlay", self.show_fps_overlay.to_string()),
            ("master_volume", self.master_volume.to_string()),
            ("music_volume", self.music_volume.to_string()),
            ("sfx_volume", self.sfx_volume.to_string()),
            ("audio_muted", self.audio_muted.to_string()),
            ("camera_speed", self.camera_speed.to_string()),
            ("edge_scroll", self.edge_scroll.to_string()),
            ("fps_cap", self.fps_cap.to_string()),
            ("skip_splash", self.skip_splash.to_string()),
            ("smooth_animations", self.smooth_animations.to_string()),
            ("controller_enabled", self.controller_enabled.to_string()),
            ("controller_hints", self.controller_hints.to_string()),
            (
                "controller_hints_seen",
                self.controller_hints_seen.to_string(),
            ),
            (
                "controller_cursor_speed",
                self.controller_cursor_speed.to_string(),
            ),
            (
                "controller_camera_speed",
                self.controller_camera_speed.to_string(),
            ),
            (
                "controller_magnetism",
                self.controller_magnetism.to_string(),
            ),
        ]
    }
    pub fn startup_line(&self) -> String {
        let mut line = format!("Render settings: {}", self.preset);
        for ((key, value), (_, original)) in
            self.values().into_iter().zip(Self::original().values())
        {
            if value != original {
                line.push_str(&format!(" {key}={value}"));
            }
        }
        line
    }
}
/// Pending engine settings are independent of the active renderer until restart.
/// Keeping the opening snapshot also makes an unchanged visit a strict no-op.
pub struct EnginePage {
    pub settings: RenderSettings,
    opened: Option<RenderSettings>,
    pub selected: usize,
    pub error: Option<String>,
    pointer: Option<[f32; 2]>,
    pressed: Option<usize>,
}
impl EnginePage {
    pub const LABELS: [&'static str; 15] = [
        "Preset",
        "Render scale",
        "MSAA",
        "Post AA",
        "Anisotropy",
        "Present filter",
        "UI filter",
        "Draw distance scale",
        "Texture overrides",
        "Frame layout",
        "Fog",
        "Window size",
        "Window mode",
        "Turbo speed",
        "Modern camera",
    ];
    pub fn new(settings: RenderSettings) -> Self {
        Self {
            settings,
            opened: None,
            selected: 0,
            error: None,
            pointer: None,
            pressed: None,
        }
    }
    pub fn visible(&self) -> bool {
        self.opened.is_some()
    }
    pub fn open(&mut self) {
        self.opened = Some(self.settings.clone());
        self.selected = 0;
        self.error = None;
        self.pressed = None;
    }
    /// Legacy profile-owned settings route retained for isolated callers.
    pub fn close(&mut self, profile_root: &Path) -> Result<(), String> {
        self.close_with_store(&storage::Store::Profile(profile_root.into()))
    }
    /// On failure keep the page and edits available for retry.
    pub fn close_with_store(&mut self, store: &storage::Store) -> Result<(), String> {
        if self
            .opened
            .as_ref()
            .is_some_and(|before| *before != self.settings)
        {
            store.save(&self.settings)?;
        }
        self.opened = None;
        self.pressed = None;
        Ok(())
    }
    pub fn values(&self) -> Vec<String> {
        std::iter::once(self.settings.preset.to_string())
            .chain(
                self.settings
                    .values()
                    .into_iter()
                    .take(Self::LABELS.len() - 1)
                    .map(|(_, value)| value),
            )
            .collect()
    }
    pub fn row_bounds(row: usize) -> [f32; 4] {
        [72., 94. + row as f32 * 18., 568., 111. + row as f32 * 18.]
    }
    pub fn pointer(&mut self, pointer: Option<[f32; 2]>) {
        self.pointer = pointer;
        if let Some(row) = self.hit() {
            self.selected = row;
        }
    }
    fn hit(&self) -> Option<usize> {
        let [x, y] = self.pointer?;
        (0..Self::LABELS.len()).find(|&row| {
            let [l, t, r, b] = Self::row_bounds(row);
            x >= l && x <= r && y >= t && y <= b
        })
    }
    pub fn mouse(&mut self, down: bool) {
        if down {
            self.pressed = self.hit();
        } else if let Some(row) = self.pressed.take()
            && self.hit() == Some(row)
        {
            self.selected = row;
            self.cycle(1);
        }
    }
    pub fn cancel_press(&mut self) {
        self.pressed = None;
    }
    pub fn cycle(&mut self, direction: i32) {
        fn next<T: Copy + PartialEq>(current: T, values: &[T], direction: i32) -> T {
            let index = values.iter().position(|&v| v == current);
            let index = index.map_or(if direction < 0 { values.len() - 1 } else { 0 }, |i| {
                (i as i32 + direction).rem_euclid(values.len() as i32) as usize
            });
            values[index]
        }
        let s = &mut self.settings;
        match self.selected {
            0 => {
                let target = next(
                    s.preset,
                    &[Preset::Original, Preset::Enhanced, Preset::Custom],
                    direction,
                );
                *s = s.with_preset_preserving_host_prefs(target);
                return;
            }
            1 => {
                s.render_scale = next(
                    s.render_scale,
                    &[
                        RenderScale::Fixed,
                        RenderScale::Native,
                        RenderScale::Factor(0.5),
                        RenderScale::Factor(0.75),
                        RenderScale::Factor(1.25),
                        RenderScale::Factor(1.5),
                        RenderScale::Factor(2.),
                    ],
                    direction,
                )
            }
            2 => s.msaa = next(s.msaa, &[1, 2, 4, 8], direction),
            3 => s.post_aa = next(s.post_aa, &[PostAa::Off, PostAa::Fxaa], direction),
            4 => s.anisotropy = next(s.anisotropy, &[1, 2, 4, 8, 16], direction),
            5 => {
                s.present_filter = next(
                    s.present_filter,
                    &[
                        PresentFilter::Linear,
                        PresentFilter::Nearest,
                        PresentFilter::SharpBilinear,
                    ],
                    direction,
                )
            }
            6 => {
                s.ui_filter = next(
                    s.ui_filter,
                    &[UiFilter::Original, UiFilter::Mmpx2x],
                    direction,
                )
            }
            7 => {
                s.draw_distance_scale =
                    next(s.draw_distance_scale, &[1., 1.25, 1.5, 1.75, 2.], direction)
            }
            8 => s.texture_overrides = !s.texture_overrides,
            9 => {
                s.frame_layout = next(
                    s.frame_layout,
                    &[
                        FrameLayout::Stretch,
                        FrameLayout::Pillarbox,
                        FrameLayout::Aspect,
                        FrameLayout::Widescreen,
                        FrameLayout::Integer,
                    ],
                    direction,
                )
            }
            10 => s.fog = !s.fog,
            11 => {
                s.window_size = next(
                    s.window_size,
                    &[
                        None,
                        Some((800, 600)),
                        Some((1024, 768)),
                        Some((1280, 720)),
                        Some((1440, 900)),
                        Some((1600, 900)),
                        Some((1920, 1080)),
                        Some((2560, 1440)),
                        Some((2560, 1600)),
                        Some((3840, 2160)),
                    ],
                    direction,
                );
                return;
            }
            12 => {
                s.window_mode = next(
                    s.window_mode,
                    &[WindowMode::Windowed, WindowMode::Borderless],
                    direction,
                );
                return;
            }
            13 => s.turbo_speed = !s.turbo_speed,
            14 => s.modern_camera = !s.modern_camera,
            _ => return,
        }
        s.preset = Preset::Custom;
    }
}

fn finite_range(value: &str, min: f32, max: f32) -> Option<f32> {
    value
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && (min..=max).contains(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn engine_ini_round_trip_and_only_overrides() {
        let custom = RenderSettings::parse("preset=enhanced\npost_aa=fxaa\nmsaa=2");
        for settings in [
            RenderSettings::original(),
            RenderSettings::enhanced(),
            custom,
        ] {
            assert_eq!(RenderSettings::parse(&settings.to_ini()), settings);
        }
        assert!(RenderSettings::original().to_ini().is_empty());
        assert_eq!(RenderSettings::enhanced().to_ini(), "preset = enhanced\n");
        let settings = RenderSettings::parse("msaa=2\nanisotropy=1\ntexture_overrides=false");
        assert_eq!(settings.to_ini(), "preset = custom\nmsaa = 2\n");
    }
    #[test]
    fn cycling_the_graphics_preset_keeps_camera_feel_frame_pacing_and_other_host_prefs() {
        let mut chosen = RenderSettings::original();
        chosen.camera_speed = 140;
        chosen.edge_scroll = false;
        chosen.fps_cap = FpsCap::Cap120;
        chosen.window_size = Some((1600, 900));
        chosen.window_mode = WindowMode::Borderless;
        chosen.show_fps_overlay = true;
        chosen.master_volume = 40;
        chosen.music_volume = 30;
        chosen.sfx_volume = 20;
        chosen.audio_muted = true;
        chosen.skip_splash = true;
        // The same walk the Engine Settings preset row takes, both ways.
        for target in [
            Preset::Enhanced,
            Preset::Original,
            Preset::Custom,
            Preset::Enhanced,
        ] {
            let next = chosen.with_preset_preserving_host_prefs(target);
            assert_eq!(next.preset, target);
            assert_eq!(next.camera_speed, 140, "{target}");
            assert!(!next.edge_scroll, "{target}");
            assert_eq!(next.fps_cap, FpsCap::Cap120, "{target}");
            assert_eq!(next.window_size, Some((1600, 900)), "{target}");
            assert_eq!(next.window_mode, WindowMode::Borderless, "{target}");
            assert!(next.show_fps_overlay && next.audio_muted && next.skip_splash);
            assert_eq!(
                (next.master_volume, next.music_volume, next.sfx_volume),
                (40, 30, 20)
            );
            // They survive the engine.ini round trip as well.
            let reloaded = RenderSettings::parse(&next.to_ini());
            assert_eq!(reloaded.camera_speed, 140, "{target}");
            assert!(!reloaded.edge_scroll, "{target}");
            assert_eq!(reloaded.fps_cap, FpsCap::Cap120, "{target}");
            chosen = next;
        }
        // The graphics themselves still follow the preset.
        let original = chosen.with_preset_preserving_host_prefs(Preset::Original);
        assert_eq!(
            original.frame_layout,
            RenderSettings::original().frame_layout
        );
        assert!(!original.smooth_animations);
        let enhanced = chosen.with_preset_preserving_host_prefs(Preset::Enhanced);
        assert_eq!(enhanced.msaa, RenderSettings::enhanced().msaa);
        assert!(enhanced.smooth_animations);
    }
    #[test]
    fn smooth_animations_defaults_parse_cli_and_ini_round_trip() {
        // Original stays the exact 25 Hz presentation; Enhanced opts in.
        assert!(!RenderSettings::original().smooth_animations);
        assert!(!RenderSettings::default().smooth_animations);
        assert!(RenderSettings::enhanced().smooth_animations);
        assert!(!RenderSettings::parse("").smooth_animations);
        assert!(RenderSettings::parse("preset=enhanced").smooth_animations);
        // The Original preset has no file representation, so it cannot drift.
        assert!(RenderSettings::original().to_ini().is_empty());
        assert_eq!(RenderSettings::enhanced().to_ini(), "preset = enhanced\n");
        assert!(!RenderSettings::original().startup_line().contains("smooth"));
        assert!(
            RenderSettings::enhanced()
                .startup_line()
                .contains("smooth_animations=true")
        );

        // An explicit key overrides either base and makes the preset Custom.
        let on = RenderSettings::parse("smooth_animations=true");
        assert!(on.smooth_animations && on.preset == Preset::Custom);
        assert_eq!(on.to_ini(), "preset = custom\nsmooth_animations = true\n");
        assert_eq!(RenderSettings::parse(&on.to_ini()), on);
        let off = RenderSettings::parse("preset=enhanced\nsmooth_animations=false");
        assert!(!off.smooth_animations && off.preset == Preset::Custom);
        assert_eq!(RenderSettings::parse(&off.to_ini()), off);

        // A bad value resets just this key to the Original value.
        let mut warnings = Vec::new();
        let bad = RenderSettings::parse_with_warning(
            "preset=enhanced\nsmooth_animations=sometimes",
            |message| warnings.push(message),
        );
        assert!(!bad.smooth_animations);
        assert_eq!(warnings.len(), 1);

        // `--render smooth_animations=...` layers over the CLI preset.
        let mut cli = RenderSettings::original();
        cli.apply_cli(None, &["smooth_animations=true".into()]);
        assert!(cli.smooth_animations);
        let mut cli = RenderSettings::original();
        cli.apply_cli(Some("enhanced"), &[]);
        assert!(cli.smooth_animations);
        cli.apply_cli(None, &["smooth_animations=false".into()]);
        assert!(!cli.smooth_animations);
        let mut cli = RenderSettings::enhanced();
        cli.apply_cli(Some("original"), &[]);
        assert!(!cli.smooth_animations);
    }

    #[test]
    fn engine_page_saves_only_changed_visits_and_preserves_original_files() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-page-save");
        let root = scratch.0.join("settings");
        let mut page = EnginePage::new(RenderSettings::original());
        page.open();
        page.close_with_store(&storage::Store::Profile(root.clone()))
            .unwrap();
        assert!(
            !root.exists(),
            "no directory or file created on an unchanged visit"
        );
        fs::create_dir_all(&root).unwrap();
        let path = root.join("engine.ini");
        fs::write(
            &path,
            "# keep comments verbatim on no-op\npreset = original\n",
        )
        .unwrap();
        fs::write(root.join("MTOPT001"), b"original options").unwrap();
        page.open();
        page.close_with_store(&storage::Store::Profile(root.clone()))
            .unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# keep comments verbatim on no-op\npreset = original\n"
        );
        page.open();
        page.cycle(1); // Enhanced resets all fields.
        assert_eq!(page.settings, RenderSettings::enhanced());
        page.selected = 2;
        page.cycle(-1);
        assert_eq!(page.settings.preset, Preset::Custom);
        assert_eq!(page.settings.msaa, 2);
        page.close_with_store(&storage::Store::Profile(root.clone()))
            .unwrap();
        assert_eq!(RenderSettings::load(&root), page.settings);
        assert_eq!(
            fs::read(root.join("MTOPT001")).unwrap(),
            b"original options"
        );
        assert_eq!(
            fs::read_dir(&root)
                .unwrap()
                .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
                .count(),
            2,
            "temporary file removed"
        );
        page.open();
        page.selected = 0;
        page.cycle(1); // Custom -> Original
        assert_eq!(page.settings, RenderSettings::original());
        page.close_with_store(&storage::Store::Profile(root.clone()))
            .unwrap();
        assert!(!path.exists());
    }
    #[test]
    fn fog_defaults_on_and_page_choice_persists() {
        assert!(RenderSettings::default().fog);
        assert!(RenderSettings::enhanced().fog);
        assert!(RenderSettings::parse("").fog);
        let scratch = openmt2001::fixtures::ScratchDirectory::new("fog-settings");
        let mut page = EnginePage::new(RenderSettings::load(&scratch.0));
        page.open();
        let fog_row = EnginePage::LABELS.iter().position(|s| *s == "Fog").unwrap();
        page.selected = fog_row;
        page.cycle(1);
        assert!(!page.settings.fog);
        page.close(&scratch.0).unwrap();
        assert_eq!(
            fs::read_to_string(scratch.0.join("engine.ini")).unwrap(),
            "preset = custom\nfog = false\n"
        );
        assert_eq!(RenderSettings::load(&scratch.0), page.settings);
        page.open();
        page.selected = fog_row;
        page.cycle(-1);
        page.close(&scratch.0).unwrap();
        assert!(RenderSettings::load(&scratch.0).fog);
    }
    #[test]
    fn fog_cli_override_does_not_change_the_saved_page() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("fog-cli");
        let saved = RenderSettings::original();
        let mut effective = saved.clone();
        effective.apply_cli(None, &["fog=false".into()]);
        assert!(!effective.fog);
        let mut page = EnginePage::new(RenderSettings::load(&scratch.0));
        page.open();
        page.close(&scratch.0).unwrap();
        assert!(page.settings.fog);
        assert!(!scratch.0.join("engine.ini").exists());
        effective.apply_cli(Some("enhanced"), &[]);
        assert!(effective.fog);
    }
    #[test]
    fn turbo_speed_and_modern_camera_default_off_and_round_trip() {
        assert!(!RenderSettings::default().turbo_speed);
        assert!(!RenderSettings::default().modern_camera);
        assert!(!RenderSettings::enhanced().turbo_speed);
        assert!(!RenderSettings::enhanced().modern_camera);

        let parsed = RenderSettings::parse("turbo_speed=true\nmodern_camera=true\n");
        assert_eq!(parsed.preset, Preset::Custom);
        assert!(parsed.turbo_speed);
        assert!(parsed.modern_camera);
        assert_eq!(RenderSettings::parse(&parsed.to_ini()), parsed);

        let mut cli = RenderSettings::original();
        cli.apply_cli(
            None,
            &["turbo_speed=true".into(), "modern_camera=true".into()],
        );
        assert!(cli.turbo_speed && cli.modern_camera);
        cli.apply_cli(Some("original"), &[]);
        assert!(!cli.turbo_speed && !cli.modern_camera);

        let scratch = openmt2001::fixtures::ScratchDirectory::new("qol-settings");
        let mut page = EnginePage::new(RenderSettings::load(&scratch.0));
        page.open();
        let turbo_row = EnginePage::LABELS
            .iter()
            .position(|s| *s == "Turbo speed")
            .unwrap();
        let cam_row = EnginePage::LABELS
            .iter()
            .position(|s| *s == "Modern camera")
            .unwrap();
        page.selected = turbo_row;
        page.cycle(1);
        page.selected = cam_row;
        page.cycle(1);
        assert!(page.settings.turbo_speed && page.settings.modern_camera);
        page.close(&scratch.0).unwrap();
        let reloaded = RenderSettings::load(&scratch.0);
        assert!(reloaded.turbo_speed && reloaded.modern_camera);
    }
    #[test]
    fn engine_page_keeps_edits_when_save_fails_and_can_retry() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-page-error");
        let root = scratch.0.join("settings");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir(root.join("engine.ini")).unwrap();
        let mut page = EnginePage::new(RenderSettings::original());
        page.open();
        page.cycle(1);
        assert!(
            page.close_with_store(&storage::Store::Profile(root.clone()))
                .is_err()
        );
        assert!(page.visible());
        assert_eq!(
            fs::read_dir(&root)
                .unwrap()
                .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
                .count(),
            1
        );
        fs::remove_dir(root.join("engine.ini")).unwrap();
        page.close_with_store(&storage::Store::Profile(root.clone()))
            .unwrap();
        assert!(!page.visible());
        assert_eq!(RenderSettings::load(&root), RenderSettings::enhanced());
    }
    #[test]
    fn engine_page_frame_layout_cycles_legal_values_and_clicks_on_release() {
        let mut page = EnginePage::new(RenderSettings::original());
        page.open();
        for (row, count) in [
            (1, 7),
            (2, 4),
            (3, 2),
            (4, 5),
            (5, 3),
            (6, 2),
            (7, 5),
            (8, 2),
            (9, 5),
            (10, 2),
            (11, 10),
            (12, 2),
            (13, 2),
            (14, 2),
        ] {
            page.settings = RenderSettings::original();
            page.selected = row;
            let initial = page.values()[row].clone();
            for _ in 0..count {
                page.cycle(1);
            }
            assert_eq!(page.values()[row], initial);
            page.cycle(-1);
            page.cycle(1);
            assert_eq!(page.values()[row], initial);
        }
        page.settings = RenderSettings::original();
        page.selected = 9;
        page.cycle(1);
        assert_eq!(page.settings.frame_layout, FrameLayout::Pillarbox);
        page.cycle(1);
        assert_eq!(page.settings.frame_layout, FrameLayout::Aspect);
        page.cycle(1);
        assert_eq!(page.settings.frame_layout, FrameLayout::Widescreen);
        page.cycle(1);
        assert_eq!(page.settings.frame_layout, FrameLayout::Integer);
        page.cycle(1);
        assert_eq!(page.settings.frame_layout, FrameLayout::Stretch);
        page.settings = RenderSettings::original();
        let [_, top, _, bottom] = EnginePage::row_bounds(2);
        page.pointer(Some([400., (top + bottom) / 2.]));
        page.mouse(true);
        assert_eq!(page.settings.msaa, 1);
        page.mouse(false);
        assert_eq!(page.settings.msaa, 2);
        page.mouse(true);
        page.pointer(None);
        page.mouse(false);
        assert_eq!(page.settings.msaa, 2);
    }
    #[test]
    fn frame_layout_defaults_presets_and_cli() {
        assert_eq!(
            RenderSettings::original().frame_layout,
            FrameLayout::Stretch
        );
        assert_eq!(
            RenderSettings::enhanced().frame_layout,
            FrameLayout::Widescreen
        );
        let mut settings = RenderSettings::parse("frame_layout=pillarbox");
        assert_eq!(settings.frame_layout, FrameLayout::Pillarbox);
        settings.apply_cli(Some("original"), &[]);
        assert_eq!(settings.frame_layout, FrameLayout::Stretch);
        settings.apply_cli(Some("enhanced"), &[]);
        assert_eq!(settings.frame_layout, FrameLayout::Widescreen);
        settings.apply_cli(None, &["frame_layout=pillarbox".into()]);
        assert_eq!(settings.frame_layout, FrameLayout::Pillarbox);
        assert!(settings.startup_line().contains("frame_layout=pillarbox"));
        settings.apply_cli(None, &["frame_layout=aspect".into()]);
        assert_eq!(settings.frame_layout, FrameLayout::Aspect);
        assert_eq!(
            RenderSettings::parse("frame_layout=aspect").frame_layout,
            FrameLayout::Aspect
        );
        settings.apply_cli(None, &["frame_layout=widescreen".into()]);
        assert_eq!(settings.frame_layout, FrameLayout::Widescreen);
        assert!(settings.startup_line().contains("frame_layout=widescreen"));
        assert_eq!(
            RenderSettings::parse("frame_layout=widescreen").frame_layout,
            FrameLayout::Widescreen
        );
        settings.apply_cli(None, &["frame_layout=integer".into()]);
        assert_eq!(settings.frame_layout, FrameLayout::Integer);
        assert!(settings.startup_line().contains("frame_layout=integer"));
        assert_eq!(
            RenderSettings::parse("frame_layout=integer").frame_layout,
            FrameLayout::Integer
        );
    }
    #[test]
    fn original_is_default_and_empty_or_missing_file() {
        assert_eq!(RenderSettings::default(), RenderSettings::original());
        assert_eq!(
            RenderSettings::parse("  # empty\n"),
            RenderSettings::original()
        );
        let scratch = openmt2001::fixtures::ScratchDirectory::new("render-settings-missing");
        // The parent is reserved; this child must remain absent until saved.
        let root = scratch.0.join("settings");
        assert_eq!(RenderSettings::load(&root), RenderSettings::original());
        assert!(!root.exists());
        fs::create_dir(&root).unwrap();
        let path = root.join("engine.ini");
        fs::write(&path, "").unwrap();
        assert_eq!(RenderSettings::load(&root), RenderSettings::original());
        let text = "present_filter = nearest # retained verbatim\n";
        fs::write(&path, text).unwrap();
        assert_eq!(
            RenderSettings::load(&root).present_filter,
            PresentFilter::Nearest
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
    #[test]
    fn every_key_round_trips() {
        for (key, values) in [
            (
                "frame_layout",
                vec!["stretch", "pillarbox", "aspect", "widescreen", "integer"],
            ),
            ("render_scale", vec!["fixed", "native", "0.5", "1", "2"]),
            ("msaa", vec!["1", "2", "4", "8"]),
            ("post_aa", vec!["off", "fxaa"]),
            ("anisotropy", vec!["1", "2", "4", "8", "16"]),
            (
                "present_filter",
                vec!["linear", "nearest", "sharp-bilinear"],
            ),
            ("ui_filter", vec!["original", "mmpx2x"]),
            ("draw_distance_scale", vec!["1", "1.5", "2"]),
            ("texture_overrides", vec!["true", "false"]),
            ("fog", vec!["true", "false"]),
            ("turbo_speed", vec!["true", "false"]),
            ("modern_camera", vec!["true", "false"]),
            ("camera_speed", vec!["50", "100", "150", "200"]),
            ("edge_scroll", vec!["true", "false"]),
            ("fps_cap", vec!["vsync", "60", "120", "unlimited"]),
        ] {
            for value in values {
                let settings = RenderSettings::parse(&format!("{key} = {value} # comment"));
                assert_eq!(
                    settings
                        .values()
                        .into_iter()
                        .find(|(k, _)| *k == key)
                        .unwrap()
                        .1,
                    value,
                    "{key}"
                );
                let encoded: String = settings
                    .values()
                    .into_iter()
                    .map(|(k, v)| format!("{k}={v}\n"))
                    .collect();
                assert_eq!(RenderSettings::parse(&encoded), settings, "{key}={value}");
            }
        }
        for preset in ["original", "enhanced", "custom"] {
            assert_eq!(
                RenderSettings::parse(&format!("preset={preset}"))
                    .preset
                    .to_string(),
                preset
            );
        }
    }
    #[test]
    fn anisotropy_bounds_clamp_before_validating_levels_for_file_and_cli() {
        for (value, expected) in [("0", 1), ("2", 2), ("8", 8), ("37", 16)] {
            let mut warnings = Vec::new();
            let settings =
                RenderSettings::parse_with_warning(&format!("anisotropy={value}"), |warning| {
                    warnings.push(warning)
                });
            assert_eq!(settings.anisotropy, expected);
            assert!(warnings.is_empty());
            let mut cli = RenderSettings::original();
            cli.apply_cli(None, &[format!("anisotropy={value}")]);
            assert_eq!(cli, settings);
        }
        for value in ["3", "-1", "NaN", "4294967296"] {
            let mut warnings = Vec::new();
            let settings = RenderSettings::parse_with_warning(
                &format!("preset=enhanced\nanisotropy={value}"),
                |warning| warnings.push(warning),
            );
            assert_eq!(settings.anisotropy, 1);
            assert_eq!(settings.msaa, 4, "other options retain their values");
            assert_eq!(warnings.len(), 1);
        }
    }
    #[test]
    fn msaa_and_anisotropy_round_trip_through_engine_owned_stores() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("render-sampling-settings");
        let profile = scratch.0.join("profile");
        let config = scratch.0.join("config.json");
        fs::create_dir(&profile).unwrap();
        let sentinel = profile.join("player-data.bin");
        fs::write(&sentinel, b"qa-653").unwrap();
        for (msaa, anisotropy) in [(1, 1), (2, 4), (4, 8), (8, 37)] {
            let settings = RenderSettings::parse(&format!("msaa={msaa}\nanisotropy={anisotropy}"));
            settings.save(&profile).unwrap();
            assert_eq!(RenderSettings::load(&profile), settings);
            storage::save(&config, &settings).unwrap();
            assert_eq!(storage::load(&profile, &config).unwrap(), settings);
            // CLI settings remain temporary and cannot change persisted requests.
            let mut effective = settings.clone();
            effective.apply_cli(None, &["msaa=1".into(), "anisotropy=1".into()]);
            assert_eq!((effective.msaa, effective.anisotropy), (1, 1));
            assert_eq!(storage::load(&profile, &config).unwrap(), settings);
            assert_eq!(fs::read(&sentinel).unwrap(), b"qa-653");
        }
        let original = RenderSettings::original();
        original.save(&profile).unwrap();
        storage::save(&config, &original).unwrap();
        assert!(!profile.join("engine.ini").exists());
        assert_eq!(storage::load(&profile, &config).unwrap(), original);
        assert_eq!(fs::read(&sentinel).unwrap(), b"qa-653");
    }
    #[test]
    fn invalid_values_reset_only_the_field_and_warn_once() {
        for (key, value) in [
            ("frame_layout", "bad"),
            ("render_scale", "NaN"),
            ("render_scale", "0.49"),
            ("render_scale", "2.01"),
            ("msaa", "3"),
            ("post_aa", "smaa"),
            ("anisotropy", "3"),
            ("present_filter", "cubic"),
            ("ui_filter", "nearest"),
            ("draw_distance_scale", "inf"),
            ("draw_distance_scale", "0.9"),
            ("draw_distance_scale", "2.1"),
            ("texture_overrides", "yes"),
            ("fog", "yes"),
            ("window_size", "0x720"),
            ("window_size", "not-a-size"),
            ("window_mode", "exclusive"),
            ("show_fps_overlay", "yes"),
            ("master_volume", "-1"),
            ("music_volume", "loud"),
            ("sfx_volume", "NaN"),
            ("audio_muted", "yes"),
            ("camera_speed", "fast"),
            ("edge_scroll", "maybe"),
            ("fps_cap", "144"),
        ] {
            let mut warnings = Vec::new();
            let settings = RenderSettings::parse_with_warning(
                &format!("preset=enhanced\n{key}={value}"),
                |w| warnings.push(w),
            );
            assert_eq!(warnings.len(), 1);
            let actual = settings
                .values()
                .into_iter()
                .find(|(k, _)| *k == key)
                .unwrap()
                .1;
            let original = RenderSettings::original()
                .values()
                .into_iter()
                .find(|(k, _)| *k == key)
                .unwrap()
                .1;
            assert_eq!(actual, original, "{key}");
        }
        for entry in ["unknown=true", "no equals", "preset=bad"] {
            let mut warnings = Vec::new();
            assert_eq!(
                RenderSettings::parse_with_warning(entry, |w| warnings.push(w)),
                RenderSettings::original()
            );
            assert_eq!(warnings.len(), 1);
        }
    }
    #[test]
    fn cli_preset_precedes_ordered_overrides() {
        let mut settings = RenderSettings::parse("present_filter=nearest\nmsaa=8");
        settings.apply_cli(
            Some("enhanced"),
            &[
                "msaa=2".into(),
                "present_filter=nearest".into(),
                "msaa=1".into(),
            ],
        );
        assert_eq!(settings.msaa, 1);
        assert_eq!(settings.present_filter, PresentFilter::Nearest);
        assert_eq!(settings.render_scale, RenderScale::Native);
        settings.apply_cli(Some("original"), &[]);
        assert_eq!(settings, RenderSettings::original());
        settings.apply_cli(None, &["present_filter=nearest".into()]);
        assert_eq!(settings.present_filter, PresentFilter::Nearest);
        settings.apply_cli(None, &["msaa=4".into(), "msaa=bad".into()]);
        assert_eq!(settings.msaa, RenderSettings::original().msaa);
        assert_eq!(settings.present_filter, PresentFilter::Nearest);
    }
    #[test]
    fn presets_and_startup_summary() {
        assert_eq!(
            RenderSettings::original().startup_line(),
            "Render settings: original"
        );
        let enhanced = RenderSettings::parse("preset=enhanced");
        assert_eq!(enhanced, RenderSettings::enhanced());
        assert_eq!(enhanced.post_aa, PostAa::Off);
        assert_eq!(enhanced.draw_distance_scale, 1.);
        assert!(!enhanced.texture_overrides);
        assert_eq!(
            enhanced.startup_line(),
            "Render settings: enhanced msaa=4 anisotropy=16 present_filter=sharp-bilinear ui_filter=mmpx2x frame_layout=widescreen smooth_animations=true"
        );
        assert_eq!(RenderSettings::parse("msaa=2\npreset=enhanced").msaa, 2);
    }
    #[test]
    fn original_draws_the_world_at_the_window_size_and_fixed_stays_selectable() {
        assert_eq!(RenderSettings::original().render_scale, RenderScale::Native);
        assert_eq!(RenderSettings::default().render_scale, RenderScale::Native);
        assert_eq!(RenderSettings::enhanced().render_scale, RenderScale::Native);
        let fixed = RenderSettings::parse("render_scale=fixed");
        assert_eq!(fixed.render_scale, RenderScale::Fixed);
        // Any override of a preset value makes the settings Custom.
        assert_eq!(fixed.preset, Preset::Custom);
        assert_eq!(
            fixed.startup_line(),
            "Render settings: custom render_scale=fixed"
        );
        // The engine settings file keeps the explicit value across a save.
        assert_eq!(RenderSettings::parse(&fixed.to_ini()), fixed);
        let mut cli = RenderSettings::original();
        cli.apply_cli(None, &["render_scale=fixed".into()]);
        assert_eq!(cli.render_scale, RenderScale::Fixed);
        assert_eq!(RenderSettings::original().to_ini(), "");
    }
    #[test]
    fn window_settings_round_trip_and_invalid_overrides_fall_back_to_original_defaults() {
        for text in [
            "window_size = 1280x720\n",
            "window_mode = borderless\n",
            "show_fps_overlay = true\n",
            "preset = enhanced\nwindow_size = 1920x1080\nwindow_mode = borderless\nshow_fps_overlay = true\n",
        ] {
            let parsed = RenderSettings::parse(text);
            assert_eq!(RenderSettings::parse(&parsed.to_ini()), parsed, "{text}");
        }
        let mut warnings = Vec::new();
        let settings = RenderSettings::parse_with_warning(
            "preset=enhanced\nwindow_size=1280x720\nwindow_mode=borderless\nwindow_size=0x720\nwindow_mode=exclusive\n",
            |warning| warnings.push(warning),
        );
        assert_eq!(warnings.len(), 2);
        assert_eq!(settings.preset, Preset::Enhanced);
        assert_eq!(settings.msaa, 4);
        assert_eq!(settings.window_size, None);
        assert_eq!(settings.window_mode, WindowMode::Windowed);
    }
    #[test]
    fn audio_camera_and_fps_cap_defaults_clamping_and_round_trips() {
        let orig = RenderSettings::original();
        assert_eq!(orig.master_volume, 100);
        assert_eq!(orig.music_volume, 100);
        assert_eq!(orig.sfx_volume, 100);
        assert!(!orig.audio_muted);
        assert_eq!(orig.camera_speed, 100);
        assert!(orig.edge_scroll);
        assert_eq!(orig.fps_cap, FpsCap::Vsync);
        assert_eq!(RenderSettings::enhanced().master_volume, 100);
        assert_eq!(RenderSettings::enhanced().camera_speed, 100);
        assert!(RenderSettings::enhanced().edge_scroll);
        assert_eq!(RenderSettings::enhanced().fps_cap, FpsCap::Vsync);

        // Out-of-bounds integer inputs clamp cleanly without warnings.
        let mut warnings = Vec::new();
        let clamped = RenderSettings::parse_with_warning(
            "master_volume=250\nmusic_volume=0\nsfx_volume=135\ncamera_speed=10\n",
            |w| warnings.push(w),
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(clamped.master_volume, 100);
        assert_eq!(clamped.music_volume, 0);
        assert_eq!(clamped.sfx_volume, 100);
        assert_eq!(clamped.camera_speed, 50);

        let high_speed = RenderSettings::parse_with_warning("camera_speed=999\n", |w| {
            warnings.push(w);
        });
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(high_speed.camera_speed, 200);

        // Full INI + JSON round-trip with unknown key ignored gracefully.
        let parsed = RenderSettings::parse(
            "preset=enhanced\nmaster_volume=80\nmusic_volume=60\nsfx_volume=40\naudio_muted=true\ncamera_speed=150\nedge_scroll=false\nfps_cap=120\nfuture_unknown=xyz\n",
        );
        assert_eq!(parsed.master_volume, 80);
        assert_eq!(parsed.music_volume, 60);
        assert_eq!(parsed.sfx_volume, 40);
        assert!(parsed.audio_muted);
        assert_eq!(parsed.camera_speed, 150);
        assert!(!parsed.edge_scroll);
        assert_eq!(parsed.fps_cap, FpsCap::Cap120);
        assert_eq!(RenderSettings::parse(&parsed.to_ini()), parsed);

        // Host audio preferences round-trip cleanly without clobbering the active preset.
        for (key, vals) in [
            ("master_volume", &["0", "50", "100"][..]),
            ("music_volume", &["0", "75", "100"][..]),
            ("sfx_volume", &["0", "25", "100"][..]),
            ("audio_muted", &["true", "false"][..]),
        ] {
            for value in vals {
                let s = RenderSettings::parse(&format!("{key} = {value} # comment"));
                assert_eq!(s.preset, Preset::Original, "{key}={value}");
                assert_eq!(
                    s.values().into_iter().find(|(k, _)| *k == key).unwrap().1,
                    *value
                );
                assert_eq!(RenderSettings::parse(&s.to_ini()), s, "{key}={value}");
            }
        }

        let scratch = openmt2001::fixtures::ScratchDirectory::new("f10-audio-camera-fpscap");
        let path = scratch.0.join("config.json");
        storage::save(&path, &parsed).unwrap();
        assert_eq!(storage::load(&scratch.0, &path).unwrap(), parsed);

        // FpsCap frame interval durations.
        assert_eq!(FpsCap::Vsync.frame_interval(), None);
        assert_eq!(FpsCap::Unlimited.frame_interval(), None);
        let i60 = FpsCap::Cap60.frame_interval().unwrap();
        let i120 = FpsCap::Cap120.frame_interval().unwrap();
        assert!((i60.as_secs_f64() - 1.0 / 60.0).abs() < 1e-6);
        assert!((i120.as_secs_f64() - 1.0 / 120.0).abs() < 1e-6);
        assert!(i120 < i60);
    }

    #[test]
    fn controller_hints_legacy_auto_seen_mask_and_300_cursor_speed_round_trip() {
        let mut warnings = Vec::new();
        let legacy = RenderSettings::parse_with_warning(
            "controller_hints=auto\ncontroller_hints_seen=19\ncontroller_cursor_speed=300\n",
            |w| warnings.push(w),
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(legacy.controller_hints, ControllerHintsMode::FirstUse);
        assert_eq!(legacy.controller_hints_seen, 19);
        assert_eq!(legacy.controller_cursor_speed, 300);
        assert_eq!(RenderSettings::parse(&legacy.to_ini()), legacy);

        let clamped =
            RenderSettings::parse("controller_cursor_speed=500\ncontroller_hints=brief\n");
        assert_eq!(clamped.controller_cursor_speed, 300);
        assert_eq!(clamped.controller_hints, ControllerHintsMode::Brief);
        assert_eq!(RenderSettings::parse(&clamped.to_ini()), clamped);
    }
}

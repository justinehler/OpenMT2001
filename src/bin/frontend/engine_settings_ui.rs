//! In-game Engine Settings overlay (`F10`, or `Cmd+,` / `Ctrl+,`, anywhere in menus or live city).
//!
//! Organized into three clean tabs (**Display** | **Controls & Sim** | **Audio**)
//! inside the logical `640x480` card so every row has generous breathing room
//! with zero overflow across `640x480`, `1024x768`, and `Widescreen`.
//! Supports full keyboard (`Tab`/`Shift+Tab`/`Up`/`Down`/`Left`/`Right`/`Enter`/`Esc`/`F10`/`F3`/`F8`)
//! and mouse navigation, saves changes immediately via `render_settings::storage`,
//! and emits structured `LiveApply` signals for live-reconfigurable settings.
use crate::{
    controller_hints::{BadgeTone, draw_button_badge},
    render_settings::{
        ControllerHintsMode, FpsCap, FrameLayout, PostAa, PresentFilter, Preset, RenderScale,
        RenderSettings, UiFilter, WindowMode, storage,
    },
    settings_menu::{Assets as SettingsAssets, OverlayFonts},
    ui::Surface,
};
use openmt2001::render::{PreparedScene, Renderer};

/// Logical 640x480 bounds of the main settings card.
pub const PANEL_BOUNDS: [f32; 4] = [28., 12., 612., 464.];
const TAB_TOP: f32 = 52.;
const TAB_BOTTOM: f32 = 74.;
const ROW_LEFT: f32 = 40.;
const ROW_RIGHT: f32 = 600.;
const ROW_START_Y: f32 = 82.;
const ROW_HEIGHT: f32 = 23.;
const ROW_PITCH: f32 = 25.;
const LEFT_ARROW_BOUNDS_X: [f32; 2] = [280., 302.];
const VALUE_BOUNDS_X: [f32; 2] = [304., 458.];
const RIGHT_ARROW_BOUNDS_X: [f32; 2] = [460., 482.];
const TAG_BOUNDS_X: [f32; 2] = [486., 596.];

pub const RESET_ORIGINAL_BUTTON: [f32; 4] = [40., 388., 208., 412.];
pub const PRESET_ENHANCED_BUTTON: [f32; 4] = [220., 388., 388., 412.];
pub const CLOSE_BUTTON: [f32; 4] = [432., 388., 600., 412.];

/// The keys that open and close the panel, as shown to the player: Cmd+, on
/// macOS and Ctrl+, elsewhere, next to F10 (which Macs often send to the
/// system as Mute unless Fn is held).
pub const SHORTCUT_LABEL: &str = if cfg!(target_os = "macos") {
    "Cmd+, / F10"
} else {
    "Ctrl+, / F10"
};

/// Whether a key press is the platform's settings shortcut: Cmd+, on macOS,
/// Ctrl+, elsewhere. Extra Alt or Shift do not count. The typed comma wins over
/// the key position so other keyboard layouts use their own comma key.
pub fn is_comma_shortcut(
    physical: winit::keyboard::PhysicalKey,
    logical: &winit::keyboard::Key,
    modifiers: winit::keyboard::ModifiersState,
    macos: bool,
) -> bool {
    use winit::keyboard::{Key, KeyCode, PhysicalKey};
    let comma = match logical {
        Key::Character(text) => text.as_str() == ",",
        _ => physical == PhysicalKey::Code(KeyCode::Comma),
    };
    let held = if macos {
        modifiers.super_key()
    } else {
        modifiers.control_key()
    };
    comma && held && !modifiers.alt_key() && !modifiers.shift_key()
}

/// Category tabs in the `F10` Engine Settings overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    Display,
    Controls,
    Audio,
    Controller,
}

impl SettingsTab {
    pub const ALL: [Self; 4] = [Self::Display, Self::Controls, Self::Audio, Self::Controller];

    pub fn label(self) -> &'static str {
        match self {
            Self::Display => "Display",
            Self::Controls => "Controls & Sim",
            Self::Audio => "Audio",
            Self::Controller => "Controller",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Display => 0,
            Self::Controls => 1,
            Self::Audio => 2,
            Self::Controller => 3,
        }
    }

    pub fn step(self, delta: i32) -> Self {
        let idx = (self.index() as i32 + delta).rem_euclid(Self::ALL.len() as i32) as usize;
        Self::ALL[idx]
    }

    pub fn rows(self) -> &'static [SettingRow] {
        match self {
            Self::Display => &DISPLAY_ROWS,
            Self::Controls => &CONTROLS_ROWS,
            Self::Audio => &AUDIO_ROWS,
            Self::Controller => &CONTROLLER_ROWS,
        }
    }

    pub fn bounds(self) -> [f32; 4] {
        match self {
            Self::Display => [40., TAB_TOP, 175., TAB_BOTTOM],
            Self::Controls => [181., TAB_TOP, 317., TAB_BOTTOM],
            Self::Audio => [323., TAB_TOP, 459., TAB_BOTTOM],
            Self::Controller => [465., TAB_TOP, 600., TAB_BOTTOM],
        }
    }
}

const DISPLAY_ROWS: [SettingRow; 12] = [
    SettingRow::Preset,
    SettingRow::WindowMode,
    SettingRow::WindowSize,
    SettingRow::FrameLayout,
    SettingRow::FpsCap,
    SettingRow::RenderScale,
    SettingRow::Msaa,
    SettingRow::PostAa,
    SettingRow::Anisotropy,
    SettingRow::PresentFilter,
    SettingRow::UiFilter,
    SettingRow::SmoothAnimations,
];

const CONTROLS_ROWS: [SettingRow; 9] = [
    SettingRow::DrawDistance,
    SettingRow::Fog,
    SettingRow::TextureOverrides,
    SettingRow::FpsOverlay,
    SettingRow::TurboSpeed,
    SettingRow::ModernCamera,
    SettingRow::CameraSpeed,
    SettingRow::EdgeScroll,
    SettingRow::SkipSplash,
];

const AUDIO_ROWS: [SettingRow; 4] = [
    SettingRow::MasterVolume,
    SettingRow::MusicVolume,
    SettingRow::SfxVolume,
    SettingRow::AudioMuted,
];

const CONTROLLER_ROWS: [SettingRow; 5] = [
    SettingRow::ControllerEnabled,
    SettingRow::ControllerHints,
    SettingRow::ControllerCursorSpeed,
    SettingRow::ControllerCameraSpeed,
    SettingRow::ControllerMagnetism,
];

pub const CONTROLLER_HINTS_CHOICES: &[ControllerHintsMode] = &[
    ControllerHintsMode::FirstUse,
    ControllerHintsMode::Brief,
    ControllerHintsMode::Always,
    ControllerHintsMode::Off,
];

pub const CURSOR_SPEED_CHOICES: &[u16] = &[50, 75, 100, 125, 150, 175, 200, 225, 250, 275, 300];

/// Ordered frame layout options; adding a new `FrameLayout` variant is a 1-line
/// addition here and in `frame_layout_label`.
pub const FRAME_LAYOUT_CHOICES: &[FrameLayout] = &[
    FrameLayout::Stretch,
    FrameLayout::Pillarbox,
    FrameLayout::Aspect,
    FrameLayout::Widescreen,
    FrameLayout::Integer,
];

/// Display label for `FrameLayout`.
pub fn frame_layout_label(layout: FrameLayout) -> &'static str {
    match layout {
        FrameLayout::Stretch => "Stretch",
        FrameLayout::Pillarbox => "Pillarbox",
        FrameLayout::Aspect => "Aspect",
        FrameLayout::Widescreen => "Widescreen",
        FrameLayout::Integer => "Integer",
    }
}

pub const FPS_CAP_CHOICES: &[FpsCap] = &[
    FpsCap::Vsync,
    FpsCap::Cap60,
    FpsCap::Cap120,
    FpsCap::Unlimited,
];

pub const CAMERA_SPEED_CHOICES: &[u8] = &[50, 75, 100, 125, 150, 175, 200];
pub const VOLUME_CHOICES: &[u8] = &{
    let mut steps = [0u8; 11];
    let mut index = 0;
    while index < steps.len() {
        steps[index] = (index as u8) * 10;
        index += 1;
    }
    steps
};

const RENDER_SCALE_CHOICES: &[RenderScale] = &[
    RenderScale::Native,
    RenderScale::Fixed,
    RenderScale::Factor(0.75),
    RenderScale::Factor(1.0),
    RenderScale::Factor(1.25),
    RenderScale::Factor(1.5),
    RenderScale::Factor(2.0),
];

const MSAA_CHOICES: &[u8] = &[1, 2, 4, 8];
const POST_AA_CHOICES: &[PostAa] = &[PostAa::Off, PostAa::Fxaa];
const ANISOTROPY_CHOICES: &[u8] = &[1, 2, 4, 8, 16];
const PRESENT_FILTER_CHOICES: &[PresentFilter] = &[
    PresentFilter::Linear,
    PresentFilter::Nearest,
    PresentFilter::SharpBilinear,
];
const UI_FILTER_CHOICES: &[UiFilter] = &[UiFilter::Original, UiFilter::Mmpx2x];
const DRAW_DISTANCE_CHOICES: &[f32] = &[1.0, 1.25, 1.5, 2.0];
const WINDOW_MODE_CHOICES: &[WindowMode] = &[WindowMode::Windowed, WindowMode::Borderless];
const WINDOW_SIZE_CHOICES: &[Option<(u32, u32)>] = &[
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
];

/// When a setting change takes visual effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyTiming {
    Preset,
    Live,
    NextLaunch,
}

/// Every configurable row in the Engine Settings overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingRow {
    Preset,
    WindowMode,
    WindowSize,
    FrameLayout,
    FpsCap,
    RenderScale,
    Msaa,
    PostAa,
    Anisotropy,
    PresentFilter,
    UiFilter,
    SmoothAnimations,
    DrawDistance,
    Fog,
    TextureOverrides,
    FpsOverlay,
    TurboSpeed,
    ModernCamera,
    CameraSpeed,
    EdgeScroll,
    SkipSplash,
    MasterVolume,
    MusicVolume,
    SfxVolume,
    AudioMuted,
    ControllerEnabled,
    ControllerHints,
    ControllerCursorSpeed,
    ControllerCameraSpeed,
    ControllerMagnetism,
}

impl SettingRow {
    pub const ALL: [Self; 30] = [
        Self::Preset,
        Self::WindowMode,
        Self::WindowSize,
        Self::FrameLayout,
        Self::FpsCap,
        Self::RenderScale,
        Self::Msaa,
        Self::PostAa,
        Self::Anisotropy,
        Self::PresentFilter,
        Self::UiFilter,
        Self::SmoothAnimations,
        Self::DrawDistance,
        Self::Fog,
        Self::TextureOverrides,
        Self::FpsOverlay,
        Self::TurboSpeed,
        Self::ModernCamera,
        Self::CameraSpeed,
        Self::EdgeScroll,
        Self::SkipSplash,
        Self::MasterVolume,
        Self::MusicVolume,
        Self::SfxVolume,
        Self::AudioMuted,
        Self::ControllerEnabled,
        Self::ControllerHints,
        Self::ControllerCursorSpeed,
        Self::ControllerCameraSpeed,
        Self::ControllerMagnetism,
    ];

    pub fn tab(self) -> SettingsTab {
        match self {
            Self::Preset
            | Self::WindowMode
            | Self::WindowSize
            | Self::FrameLayout
            | Self::FpsCap
            | Self::RenderScale
            | Self::Msaa
            | Self::PostAa
            | Self::Anisotropy
            | Self::PresentFilter
            | Self::UiFilter
            | Self::SmoothAnimations => SettingsTab::Display,
            Self::DrawDistance
            | Self::Fog
            | Self::TextureOverrides
            | Self::FpsOverlay
            | Self::TurboSpeed
            | Self::ModernCamera
            | Self::CameraSpeed
            | Self::EdgeScroll
            | Self::SkipSplash => SettingsTab::Controls,
            Self::MasterVolume | Self::MusicVolume | Self::SfxVolume | Self::AudioMuted => {
                SettingsTab::Audio
            }
            Self::ControllerEnabled
            | Self::ControllerHints
            | Self::ControllerCursorSpeed
            | Self::ControllerCameraSpeed
            | Self::ControllerMagnetism => SettingsTab::Controller,
        }
    }

    pub fn tab_index(self) -> usize {
        self.tab()
            .rows()
            .iter()
            .position(|&row| row == self)
            .unwrap()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Preset => "Preset",
            Self::WindowMode => "Window Mode",
            Self::WindowSize => "Window Size",
            Self::FrameLayout => "Frame Layout",
            Self::FpsCap => "FPS Cap",
            Self::RenderScale => "Render Scale",
            Self::Msaa => "MSAA",
            Self::PostAa => "Post AA",
            Self::Anisotropy => "Anisotropy",
            Self::PresentFilter => "Present Filter",
            Self::UiFilter => "UI Filter",
            Self::SmoothAnimations => "Smooth Animations",
            Self::DrawDistance => "View Distance",
            Self::Fog => "Fog",
            Self::TextureOverrides => "Texture Overrides",
            Self::FpsOverlay => "FPS Overlay (F3)",
            Self::TurboSpeed => "Turbo Speed (8x/16x)",
            Self::ModernCamera => "Modern Camera (Alt+M)",
            Self::CameraSpeed => "Camera Speed",
            Self::EdgeScroll => "Edge Scroll",
            Self::SkipSplash => "Skip Startup Logos",
            Self::MasterVolume => "Master Level",
            Self::MusicVolume => "Music Level",
            Self::SfxVolume => "SFX Level",
            Self::AudioMuted => "Mute Audio (F8)",
            Self::ControllerEnabled => "Controller Support",
            Self::ControllerHints => "Button Hints",
            Self::ControllerCursorSpeed => "Cursor Speed",
            Self::ControllerCameraSpeed => "Stick Camera Speed",
            Self::ControllerMagnetism => "Cursor Magnetism",
        }
    }

    pub fn timing(self) -> ApplyTiming {
        match self {
            Self::Preset => ApplyTiming::Preset,
            Self::SkipSplash => ApplyTiming::NextLaunch,
            Self::WindowMode
            | Self::WindowSize
            | Self::FrameLayout
            | Self::FpsCap
            | Self::RenderScale
            | Self::Msaa
            | Self::PostAa
            | Self::Anisotropy
            | Self::PresentFilter
            | Self::UiFilter
            | Self::SmoothAnimations
            | Self::DrawDistance
            | Self::Fog
            | Self::TextureOverrides
            | Self::FpsOverlay
            | Self::TurboSpeed
            | Self::ModernCamera
            | Self::CameraSpeed
            | Self::EdgeScroll
            | Self::MasterVolume
            | Self::MusicVolume
            | Self::SfxVolume
            | Self::AudioMuted
            | Self::ControllerEnabled
            | Self::ControllerHints
            | Self::ControllerCursorSpeed
            | Self::ControllerCameraSpeed
            | Self::ControllerMagnetism => ApplyTiming::Live,
        }
    }

    pub fn display_value(self, settings: &RenderSettings) -> String {
        match self {
            Self::Preset => match settings.preset {
                Preset::Original => "Original".into(),
                Preset::Enhanced => "Enhanced".into(),
                Preset::Custom => "Custom".into(),
            },
            Self::WindowMode => match settings.window_mode {
                WindowMode::Windowed => "Windowed".into(),
                WindowMode::Borderless => "Borderless".into(),
            },
            Self::WindowSize => match settings.window_size {
                None => "Auto".into(),
                Some((w, h)) => format!("{w}x{h}"),
            },
            Self::FrameLayout => frame_layout_label(settings.frame_layout).into(),
            Self::FpsCap => match settings.fps_cap {
                FpsCap::Vsync => "VSync".into(),
                FpsCap::Cap60 => "60 FPS".into(),
                FpsCap::Cap120 => "120 FPS".into(),
                FpsCap::Unlimited => "Unlimited".into(),
            },
            Self::RenderScale => match settings.render_scale {
                RenderScale::Native => "Native".into(),
                RenderScale::Fixed => "Fixed".into(),
                RenderScale::Factor(value) => format_scale_factor(value),
            },
            Self::Msaa => format!("{}x", settings.msaa),
            Self::PostAa => match settings.post_aa {
                PostAa::Off => "Off".into(),
                PostAa::Fxaa => "FXAA".into(),
            },
            Self::Anisotropy => format!("{}x", settings.anisotropy),
            Self::PresentFilter => match settings.present_filter {
                PresentFilter::Linear => "Linear".into(),
                PresentFilter::Nearest => "Nearest".into(),
                PresentFilter::SharpBilinear => "Sharp Bilinear".into(),
            },
            Self::UiFilter => match settings.ui_filter {
                UiFilter::Original => "Original".into(),
                UiFilter::Mmpx2x => "MMPX 2x".into(),
            },
            Self::SmoothAnimations => bool_on_off(settings.smooth_animations).into(),
            Self::DrawDistance => format_scale_factor(settings.draw_distance_scale),
            Self::Fog => bool_on_off(settings.fog).into(),
            Self::TextureOverrides => bool_on_off(settings.texture_overrides).into(),
            Self::FpsOverlay => bool_on_off(settings.show_fps_overlay).into(),
            Self::TurboSpeed => bool_on_off(settings.turbo_speed).into(),
            Self::ModernCamera => bool_on_off(settings.modern_camera).into(),
            Self::CameraSpeed => format!("{}%", settings.camera_speed),
            Self::EdgeScroll => bool_on_off(settings.edge_scroll).into(),
            Self::SkipSplash => bool_on_off(settings.skip_splash).into(),
            Self::MasterVolume => format!("{}%", settings.master_volume),
            Self::MusicVolume => format!("{}%", settings.music_volume),
            Self::SfxVolume => format!("{}%", settings.sfx_volume),
            Self::AudioMuted => bool_on_off(settings.audio_muted).into(),
            Self::ControllerEnabled => bool_on_off(settings.controller_enabled).into(),
            Self::ControllerHints => match settings.controller_hints {
                ControllerHintsMode::FirstUse => "First Use".into(),
                ControllerHintsMode::Brief => "Brief".into(),
                ControllerHintsMode::Always => "Always".into(),
                ControllerHintsMode::Off => "Off".into(),
            },
            Self::ControllerCursorSpeed => format!("{}%", settings.controller_cursor_speed),
            Self::ControllerCameraSpeed => format!("{}%", settings.controller_camera_speed),
            Self::ControllerMagnetism => bool_on_off(settings.controller_magnetism).into(),
        }
    }

    pub fn volume_fill(self, settings: &RenderSettings) -> Option<f32> {
        let level = match self {
            Self::MasterVolume => settings.master_volume,
            Self::MusicVolume => settings.music_volume,
            Self::SfxVolume => settings.sfx_volume,
            _ => return None,
        };
        Some(f32::from(level.min(100)) / 100.0)
    }

    pub fn differs_from_startup(self, current: &RenderSettings, startup: &RenderSettings) -> bool {
        match self {
            Self::Preset => current.preset != startup.preset,
            Self::WindowMode => current.window_mode != startup.window_mode,
            Self::WindowSize => current.window_size != startup.window_size,
            Self::FrameLayout => current.frame_layout != startup.frame_layout,
            Self::FpsCap => current.fps_cap != startup.fps_cap,
            Self::RenderScale => current.render_scale != startup.render_scale,
            Self::Msaa => current.msaa != startup.msaa,
            Self::PostAa => current.post_aa != startup.post_aa,
            Self::Anisotropy => current.anisotropy != startup.anisotropy,
            Self::PresentFilter => current.present_filter != startup.present_filter,
            Self::UiFilter => current.ui_filter != startup.ui_filter,
            Self::SmoothAnimations => current.smooth_animations != startup.smooth_animations,
            Self::DrawDistance => {
                (current.draw_distance_scale - startup.draw_distance_scale).abs() > 1e-4
            }
            Self::Fog => current.fog != startup.fog,
            Self::TextureOverrides => current.texture_overrides != startup.texture_overrides,
            Self::FpsOverlay => current.show_fps_overlay != startup.show_fps_overlay,
            Self::TurboSpeed => current.turbo_speed != startup.turbo_speed,
            Self::ModernCamera => current.modern_camera != startup.modern_camera,
            Self::CameraSpeed => current.camera_speed != startup.camera_speed,
            Self::EdgeScroll => current.edge_scroll != startup.edge_scroll,
            Self::SkipSplash => current.skip_splash != startup.skip_splash,
            Self::MasterVolume => current.master_volume != startup.master_volume,
            Self::MusicVolume => current.music_volume != startup.music_volume,
            Self::SfxVolume => current.sfx_volume != startup.sfx_volume,
            Self::AudioMuted => current.audio_muted != startup.audio_muted,
            Self::ControllerEnabled => current.controller_enabled != startup.controller_enabled,
            Self::ControllerHints => current.controller_hints != startup.controller_hints,
            Self::ControllerCursorSpeed => {
                current.controller_cursor_speed != startup.controller_cursor_speed
            }
            Self::ControllerCameraSpeed => {
                current.controller_camera_speed != startup.controller_camera_speed
            }
            Self::ControllerMagnetism => {
                current.controller_magnetism != startup.controller_magnetism
            }
        }
    }
}

fn bool_on_off(value: bool) -> &'static str {
    if value { "On" } else { "Off" }
}

fn format_scale_factor(value: f32) -> String {
    if ((value * 10.0) - (value * 10.0).round()).abs() < 1e-3 {
        format!("{value:.1}x")
    } else {
        format!("{value:.2}x")
    }
}

/// Interactive hit target inside the Engine Settings panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Tab(SettingsTab),
    RowLeft(usize),
    RowRight(usize),
    RowBody(usize),
    ResetOriginal,
    PresetEnhanced,
    Close,
}

/// Logical keyboard actions handled while the Engine Settings overlay is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    NextTab,
    PrevTab,
    Close,
}

/// Structured live-reconfiguration signal emitted after any setting edit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveApply {
    pub window_mode: Option<WindowMode>,
    pub window_size: Option<Option<(u32, u32)>>,
    pub frame_layout: Option<FrameLayout>,
    pub fps_cap: Option<FpsCap>,
    pub render_scale: Option<RenderScale>,
    pub msaa: Option<u8>,
    pub post_aa: Option<PostAa>,
    pub anisotropy: Option<u8>,
    pub present_filter: Option<PresentFilter>,
    pub ui_filter: Option<UiFilter>,
    pub smooth_animations: Option<bool>,
    pub draw_distance_scale: Option<f32>,
    pub fog: Option<bool>,
    pub texture_overrides: Option<bool>,
    pub show_fps_overlay: Option<bool>,
    pub turbo_speed: Option<bool>,
    pub modern_camera: Option<bool>,
    pub camera_speed: Option<u8>,
    pub edge_scroll: Option<bool>,
    pub master_volume: Option<u8>,
    pub music_volume: Option<u8>,
    pub sfx_volume: Option<u8>,
    pub audio_muted: Option<bool>,
    pub controller_enabled: Option<bool>,
    pub controller_hints: Option<ControllerHintsMode>,
    pub controller_cursor_speed: Option<u16>,
    pub controller_camera_speed: Option<u8>,
    pub controller_magnetism: Option<bool>,
    pub needs_next_launch: bool,
}

impl LiveApply {
    pub fn audio_mixer_changed(&self) -> bool {
        self.master_volume.is_some()
            || self.music_volume.is_some()
            || self.sfx_volume.is_some()
            || self.audio_muted.is_some()
    }

    pub fn controller_changed(&self) -> bool {
        self.controller_enabled.is_some()
            || self.controller_hints.is_some()
            || self.controller_cursor_speed.is_some()
            || self.controller_camera_speed.is_some()
            || self.controller_magnetism.is_some()
    }

    pub fn has_live_change(&self) -> bool {
        self.window_mode.is_some()
            || self.window_size.is_some()
            || self.frame_layout.is_some()
            || self.fps_cap.is_some()
            || self.render_scale.is_some()
            || self.msaa.is_some()
            || self.post_aa.is_some()
            || self.anisotropy.is_some()
            || self.present_filter.is_some()
            || self.ui_filter.is_some()
            || self.smooth_animations.is_some()
            || self.draw_distance_scale.is_some()
            || self.fog.is_some()
            || self.texture_overrides.is_some()
            || self.show_fps_overlay.is_some()
            || self.turbo_speed.is_some()
            || self.modern_camera.is_some()
            || self.camera_speed.is_some()
            || self.edge_scroll.is_some()
            || self.audio_mixer_changed()
            || self.controller_changed()
    }
}

#[derive(Clone, PartialEq)]
struct RenderKey {
    settings: RenderSettings,
    active_tab: SettingsTab,
    selected: usize,
    hovered: Option<Control>,
    pressed: Option<Control>,
    save_error: Option<String>,
    saved_notice: bool,
    last_next_launch_only: bool,
    controller_device: Option<String>,
    controller_active: bool,
    settings_generation: u64,
}

/// Stateful controller and surface builder for the `F10` Engine Settings overlay.
pub struct EngineSettingsUi {
    pub settings: RenderSettings,
    startup: RenderSettings,
    visible: bool,
    pub active_tab: SettingsTab,
    pub selected: usize,
    pointer: Option<[f32; 2]>,
    hovered: Option<Control>,
    pressed: Option<Control>,
    right_pressed: Option<usize>,
    dirty: bool,
    pub save_error: Option<String>,
    saved_notice: bool,
    last_next_launch_only: bool,
    controller_device: Option<String>,
    controller_active: bool,
    prepared: Option<(RenderKey, PreparedScene)>,
}

impl EngineSettingsUi {
    /// `saved` comes from persistent storage (`config.json` / `engine.ini`);
    /// `startup` is the effective settings the running renderer booted with.
    pub fn new(saved: RenderSettings, startup: RenderSettings) -> Self {
        Self {
            settings: saved,
            startup,
            visible: false,
            active_tab: SettingsTab::Display,
            selected: 0,
            pointer: None,
            hovered: None,
            pressed: None,
            right_pressed: None,
            dirty: false,
            save_error: None,
            saved_notice: false,
            last_next_launch_only: false,
            controller_device: None,
            controller_active: false,
            prepared: None,
        }
    }

    pub fn set_controller_status(&mut self, device: Option<&str>, active: bool) {
        if self.controller_device.as_deref() != device {
            self.controller_device = device.map(str::to_owned);
        }
        self.controller_active = active;
    }

    /// Persist newly seen `FirstUse` hint contexts without altering any other setting.
    pub fn persist_controller_hints_seen(&mut self, seen_mask: u8, store: &storage::Store) {
        if self.settings.controller_hints_seen == seen_mask {
            return;
        }
        self.settings.controller_hints_seen = seen_mask;
        self.startup.controller_hints_seen = seen_mask;
        let _ = store.save(&self.settings);
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn active_tab(&self) -> SettingsTab {
        self.active_tab
    }

    pub fn set_tab(&mut self, tab: SettingsTab) {
        self.active_tab = tab;
        self.selected = 0;
        self.pressed = None;
        self.right_pressed = None;
        self.hovered = self.hit();
    }

    pub fn select_row(&mut self, row: SettingRow) {
        self.active_tab = row.tab();
        self.selected = row.tab_index();
    }

    pub fn selected_row(&self) -> Option<SettingRow> {
        self.active_tab.rows().get(self.selected).copied()
    }

    pub fn hovering_interactive(&self) -> bool {
        self.hovered.is_some()
    }

    pub fn open(&mut self) {
        self.visible = true;
        self.active_tab = SettingsTab::Display;
        self.selected = 0;
        self.pressed = None;
        self.right_pressed = None;
        self.save_error = None;
        self.saved_notice = false;
        self.hovered = self.hit();
    }

    /// Close the overlay. If an earlier immediate save failed, retries saving;
    /// if the retry fails, keeps the overlay open so the user can retry.
    pub fn close(&mut self, store: &storage::Store) -> Result<(), String> {
        if self.dirty {
            if let Err(error) = store.save(&self.settings) {
                self.save_error = Some(error.clone());
                return Err(error);
            }
            self.dirty = false;
            self.save_error = None;
        }
        self.visible = false;
        self.pressed = None;
        self.right_pressed = None;
        self.prepared = None;
        Ok(())
    }

    pub fn tab_bounds(tab: SettingsTab) -> [f32; 4] {
        tab.bounds()
    }

    pub fn row_bounds(row: usize) -> [f32; 4] {
        let top = ROW_START_Y + row as f32 * ROW_PITCH;
        [ROW_LEFT, top, ROW_RIGHT, top + ROW_HEIGHT]
    }

    pub fn row_left_arrow_bounds(row: usize) -> [f32; 4] {
        let [_, top, _, bottom] = Self::row_bounds(row);
        [LEFT_ARROW_BOUNDS_X[0], top, LEFT_ARROW_BOUNDS_X[1], bottom]
    }

    pub fn row_right_arrow_bounds(row: usize) -> [f32; 4] {
        let [_, top, _, bottom] = Self::row_bounds(row);
        [
            RIGHT_ARROW_BOUNDS_X[0],
            top,
            RIGHT_ARROW_BOUNDS_X[1],
            bottom,
        ]
    }

    pub fn pointer(&mut self, pointer: Option<[f32; 2]>) {
        self.pointer = pointer;
        self.hovered = self.hit();
        if let Some(Control::RowLeft(row) | Control::RowRight(row) | Control::RowBody(row)) =
            self.hovered
        {
            self.selected = row;
        }
    }

    pub fn cancel_press(&mut self) {
        self.pressed = None;
        self.right_pressed = None;
    }

    pub fn navigate(&mut self, delta: i32) {
        let count = self.active_tab.rows().len() as i32;
        if count > 0 {
            self.selected = (self.selected as i32 + delta).rem_euclid(count) as usize;
        }
    }

    /// Handle a keyboard action while open. Returns any live-apply signal.
    pub fn handle_key(&mut self, action: KeyAction, store: &storage::Store) -> LiveApply {
        match action {
            KeyAction::Up => {
                self.navigate(-1);
                LiveApply::default()
            }
            KeyAction::Down => {
                self.navigate(1);
                LiveApply::default()
            }
            KeyAction::Left => self.cycle_selected(-1, store),
            KeyAction::Right | KeyAction::Confirm => self.cycle_selected(1, store),
            KeyAction::NextTab => {
                self.set_tab(self.active_tab.step(1));
                LiveApply::default()
            }
            KeyAction::PrevTab => {
                self.set_tab(self.active_tab.step(-1));
                LiveApply::default()
            }
            KeyAction::Close => {
                if let Err(error) = self.close(store) {
                    eprintln!("Engine settings: {error}");
                }
                LiveApply::default()
            }
        }
    }

    /// Handle left mouse button press/release while open.
    pub fn mouse_left(&mut self, down: bool, store: &storage::Store) -> LiveApply {
        if down {
            self.pressed = self.hit();
            return LiveApply::default();
        }
        let Some(pressed) = self.pressed.take() else {
            return LiveApply::default();
        };
        if self.hit() != Some(pressed) {
            return LiveApply::default();
        }
        match pressed {
            Control::Tab(tab) => {
                self.set_tab(tab);
                LiveApply::default()
            }
            Control::RowLeft(row) => {
                self.selected = row;
                self.cycle_selected(-1, store)
            }
            Control::RowRight(row) | Control::RowBody(row) => {
                self.selected = row;
                self.cycle_selected(1, store)
            }
            Control::ResetOriginal => self.reset_to_original(store),
            Control::PresetEnhanced => self.apply_enhanced_preset(store),
            Control::Close => {
                if let Err(error) = self.close(store) {
                    eprintln!("Engine settings: {error}");
                }
                LiveApply::default()
            }
        }
    }

    /// Handle right mouse button press/release while open (reverse-cycles hovered row).
    pub fn mouse_right(&mut self, down: bool, store: &storage::Store) -> LiveApply {
        let hit_row = match self.hit() {
            Some(Control::RowLeft(row) | Control::RowRight(row) | Control::RowBody(row)) => {
                Some(row)
            }
            _ => None,
        };
        if down {
            self.right_pressed = hit_row;
            return LiveApply::default();
        }
        let Some(row) = self.right_pressed.take() else {
            return LiveApply::default();
        };
        if hit_row == Some(row) {
            self.selected = row;
            self.cycle_selected(-1, store)
        } else {
            LiveApply::default()
        }
    }

    /// Toggle `show_fps_overlay` from the global `F3` hotkey (works whether panel is
    /// open or closed), save immediately, and return the live-apply signal.
    pub fn toggle_fps_overlay(&mut self, store: &storage::Store) -> LiveApply {
        let before = self.settings.clone();
        self.settings.show_fps_overlay = !self.settings.show_fps_overlay;
        self.commit_change(&before, store, false)
    }

    /// Toggle `audio_muted` from the global `F8` / `Alt+Shift+M` quick-mute hotkey
    /// (works whether panel is open or closed), save immediately, and return the live-apply signal.
    pub fn toggle_audio_muted(&mut self, store: &storage::Store) -> LiveApply {
        let before = self.settings.clone();
        self.settings.audio_muted = !self.settings.audio_muted;
        self.commit_change(&before, store, false)
    }

    /// Toggle `modern_camera` from the live `Alt+M` hotkey (works whether panel is
    /// open or closed), save immediately, and return the live-apply signal.
    pub fn toggle_modern_camera(&mut self, store: &storage::Store) -> LiveApply {
        let before = self.settings.clone();
        self.settings.modern_camera = !self.settings.modern_camera;
        self.commit_change(&before, store, false)
    }

    /// Record the window mode that `F11` / `Alt+Enter` just switched the window
    /// to, so the panel shows what the window is doing. The caller already
    /// applied it to the window; the returned signal needs no further action.
    pub fn sync_window_mode(&mut self, mode: WindowMode, store: &storage::Store) -> LiveApply {
        let before = self.settings.clone();
        self.settings.window_mode = mode;
        self.commit_change(&before, store, false)
    }

    /// Reset render & simulation settings to `Preset::Original` (preserving host
    /// window, FPS HUD, and audio mixer preferences), save immediately, and emit live-apply signals.
    /// Unlike changing the preset, a reset also returns the camera feel and frame
    /// pacing (camera speed, edge scroll, FPS cap) to their defaults.
    pub fn reset_to_original(&mut self, store: &storage::Store) -> LiveApply {
        let before = self.settings.clone();
        let defaults = RenderSettings::original();
        let mut reset = self
            .settings
            .with_preset_preserving_host_prefs(Preset::Original);
        reset.camera_speed = defaults.camera_speed;
        reset.edge_scroll = defaults.edge_scroll;
        reset.fps_cap = defaults.fps_cap;
        self.settings = reset;
        self.commit_change(&before, store, true)
    }

    /// Apply `Preset::Enhanced` (preserving host window, FPS HUD, audio mixer,
    /// camera speed, edge scroll and FPS cap preferences), save immediately, and
    /// emit live-apply signals.
    pub fn apply_enhanced_preset(&mut self, store: &storage::Store) -> LiveApply {
        let before = self.settings.clone();
        self.settings = self
            .settings
            .with_preset_preserving_host_prefs(Preset::Enhanced);
        self.commit_change(&before, store, true)
    }

    /// Cycle the currently selected row by `direction` (`-1` or `+1`), save immediately,
    /// and return any live-apply signal.
    pub fn cycle_selected(&mut self, direction: i32, store: &storage::Store) -> LiveApply {
        let Some(row) = self.selected_row() else {
            return LiveApply::default();
        };
        self.cycle_row(row, direction, store)
    }

    pub fn cycle_row(
        &mut self,
        row: SettingRow,
        direction: i32,
        store: &storage::Store,
    ) -> LiveApply {
        let before = self.settings.clone();
        let mut preset_changed = false;
        let s = &mut self.settings;
        match row {
            SettingRow::Preset => {
                let target = cycle_slice(
                    s.preset,
                    &[Preset::Original, Preset::Enhanced, Preset::Custom],
                    direction,
                );
                *s = s.with_preset_preserving_host_prefs(target);
                preset_changed = true;
            }
            SettingRow::WindowMode => {
                s.window_mode = cycle_slice(s.window_mode, WINDOW_MODE_CHOICES, direction);
            }
            SettingRow::WindowSize => {
                s.window_size = cycle_slice(s.window_size, WINDOW_SIZE_CHOICES, direction);
            }
            SettingRow::FrameLayout => {
                s.frame_layout = cycle_slice(s.frame_layout, FRAME_LAYOUT_CHOICES, direction);
                s.preset = Preset::Custom;
            }
            SettingRow::FpsCap => {
                s.fps_cap = cycle_slice(s.fps_cap, FPS_CAP_CHOICES, direction);
                s.preset = Preset::Custom;
            }
            SettingRow::RenderScale => {
                s.render_scale = cycle_render_scale(s.render_scale, direction);
                s.preset = Preset::Custom;
            }
            SettingRow::Msaa => {
                s.msaa = cycle_slice(s.msaa, MSAA_CHOICES, direction);
                s.preset = Preset::Custom;
            }
            SettingRow::PostAa => {
                s.post_aa = cycle_slice(s.post_aa, POST_AA_CHOICES, direction);
                s.preset = Preset::Custom;
            }
            SettingRow::Anisotropy => {
                s.anisotropy = cycle_slice(s.anisotropy, ANISOTROPY_CHOICES, direction);
                s.preset = Preset::Custom;
            }
            SettingRow::PresentFilter => {
                s.present_filter = cycle_slice(s.present_filter, PRESENT_FILTER_CHOICES, direction);
                s.preset = Preset::Custom;
            }
            SettingRow::UiFilter => {
                s.ui_filter = cycle_slice(s.ui_filter, UI_FILTER_CHOICES, direction);
                s.preset = Preset::Custom;
            }
            SettingRow::SmoothAnimations => {
                s.smooth_animations = !s.smooth_animations;
                s.preset = Preset::Custom;
            }
            SettingRow::DrawDistance => {
                s.draw_distance_scale =
                    cycle_f32(s.draw_distance_scale, DRAW_DISTANCE_CHOICES, direction);
                s.preset = Preset::Custom;
            }
            SettingRow::Fog => {
                s.fog = !s.fog;
                s.preset = Preset::Custom;
            }
            SettingRow::TextureOverrides => {
                s.texture_overrides = !s.texture_overrides;
                s.preset = Preset::Custom;
            }
            SettingRow::FpsOverlay => {
                s.show_fps_overlay = !s.show_fps_overlay;
            }
            SettingRow::TurboSpeed => {
                s.turbo_speed = !s.turbo_speed;
                s.preset = Preset::Custom;
            }
            SettingRow::ModernCamera => {
                s.modern_camera = !s.modern_camera;
                s.preset = Preset::Custom;
            }
            SettingRow::CameraSpeed => {
                s.camera_speed = cycle_stepped_u8(s.camera_speed, CAMERA_SPEED_CHOICES, direction);
                s.preset = Preset::Custom;
            }
            SettingRow::EdgeScroll => {
                s.edge_scroll = !s.edge_scroll;
                s.preset = Preset::Custom;
            }
            // A start-up preference, not a graphics choice: the preset stays.
            SettingRow::SkipSplash => {
                s.skip_splash = !s.skip_splash;
            }
            SettingRow::MasterVolume => {
                s.master_volume = cycle_stepped_u8(s.master_volume, VOLUME_CHOICES, direction);
            }
            SettingRow::MusicVolume => {
                s.music_volume = cycle_stepped_u8(s.music_volume, VOLUME_CHOICES, direction);
            }
            SettingRow::SfxVolume => {
                s.sfx_volume = cycle_stepped_u8(s.sfx_volume, VOLUME_CHOICES, direction);
            }
            SettingRow::AudioMuted => {
                s.audio_muted = !s.audio_muted;
            }
            SettingRow::ControllerEnabled => {
                s.controller_enabled = !s.controller_enabled;
            }
            SettingRow::ControllerHints => {
                s.controller_hints =
                    cycle_slice(s.controller_hints, CONTROLLER_HINTS_CHOICES, direction);
            }
            SettingRow::ControllerCursorSpeed => {
                s.controller_cursor_speed =
                    cycle_stepped_u16(s.controller_cursor_speed, CURSOR_SPEED_CHOICES, direction);
            }
            SettingRow::ControllerCameraSpeed => {
                s.controller_camera_speed =
                    cycle_stepped_u8(s.controller_camera_speed, CAMERA_SPEED_CHOICES, direction);
            }
            SettingRow::ControllerMagnetism => {
                s.controller_magnetism = !s.controller_magnetism;
            }
        }
        self.commit_change(&before, store, preset_changed)
    }

    pub fn needs_next_launch(&self) -> bool {
        SettingRow::ALL.iter().any(|row| {
            row.timing() == ApplyTiming::NextLaunch
                && row.differs_from_startup(&self.settings, &self.startup)
        })
    }

    fn commit_change(
        &mut self,
        before: &RenderSettings,
        store: &storage::Store,
        preset_reset: bool,
    ) -> LiveApply {
        if self.settings != *before || self.dirty {
            match store.save(&self.settings) {
                Ok(()) => {
                    self.dirty = false;
                    self.save_error = None;
                    self.saved_notice = true;
                }
                Err(error) => {
                    eprintln!("Engine settings: {error}");
                    self.dirty = true;
                    self.save_error = Some(error);
                    self.saved_notice = false;
                }
            }
        }
        let after = &self.settings;
        let apply = LiveApply {
            window_mode: (after.window_mode != before.window_mode).then_some(after.window_mode),
            window_size: (after.window_size != before.window_size).then_some(after.window_size),
            frame_layout: (preset_reset || after.frame_layout != before.frame_layout)
                .then_some(after.frame_layout),
            fps_cap: (preset_reset || after.fps_cap != before.fps_cap).then_some(after.fps_cap),
            render_scale: (preset_reset || after.render_scale != before.render_scale)
                .then_some(after.render_scale),
            msaa: (preset_reset || after.msaa != before.msaa).then_some(after.msaa),
            post_aa: (preset_reset || after.post_aa != before.post_aa).then_some(after.post_aa),
            anisotropy: (preset_reset || after.anisotropy != before.anisotropy)
                .then_some(after.anisotropy),
            present_filter: (preset_reset || after.present_filter != before.present_filter)
                .then_some(after.present_filter),
            ui_filter: (preset_reset || after.ui_filter != before.ui_filter)
                .then_some(after.ui_filter),
            smooth_animations: (preset_reset
                || after.smooth_animations != before.smooth_animations)
                .then_some(after.smooth_animations),
            draw_distance_scale: (preset_reset
                || (after.draw_distance_scale - before.draw_distance_scale).abs() > 1e-4)
                .then_some(after.draw_distance_scale),
            fog: (preset_reset || after.fog != before.fog).then_some(after.fog),
            texture_overrides: (preset_reset
                || after.texture_overrides != before.texture_overrides)
                .then_some(after.texture_overrides),
            show_fps_overlay: (after.show_fps_overlay != before.show_fps_overlay)
                .then_some(after.show_fps_overlay),
            turbo_speed: (preset_reset || after.turbo_speed != before.turbo_speed)
                .then_some(after.turbo_speed),
            modern_camera: (preset_reset || after.modern_camera != before.modern_camera)
                .then_some(after.modern_camera),
            camera_speed: (preset_reset || after.camera_speed != before.camera_speed)
                .then_some(after.camera_speed),
            edge_scroll: (preset_reset || after.edge_scroll != before.edge_scroll)
                .then_some(after.edge_scroll),
            master_volume: (after.master_volume != before.master_volume)
                .then_some(after.master_volume),
            music_volume: (after.music_volume != before.music_volume).then_some(after.music_volume),
            sfx_volume: (after.sfx_volume != before.sfx_volume).then_some(after.sfx_volume),
            audio_muted: (after.audio_muted != before.audio_muted).then_some(after.audio_muted),
            controller_enabled: (after.controller_enabled != before.controller_enabled)
                .then_some(after.controller_enabled),
            controller_hints: (after.controller_hints != before.controller_hints)
                .then_some(after.controller_hints),
            controller_cursor_speed: (after.controller_cursor_speed
                != before.controller_cursor_speed)
                .then_some(after.controller_cursor_speed),
            controller_camera_speed: (after.controller_camera_speed
                != before.controller_camera_speed)
                .then_some(after.controller_camera_speed),
            controller_magnetism: (after.controller_magnetism != before.controller_magnetism)
                .then_some(after.controller_magnetism),
            needs_next_launch: self.needs_next_launch(),
        };
        self.last_next_launch_only =
            after.skip_splash != before.skip_splash && !apply.has_live_change();
        apply
    }

    fn hit(&self) -> Option<Control> {
        let [x, y] = self.pointer?;
        for tab in SettingsTab::ALL {
            if in_bounds([x, y], tab.bounds()) {
                return Some(Control::Tab(tab));
            }
        }
        if in_bounds([x, y], RESET_ORIGINAL_BUTTON) {
            return Some(Control::ResetOriginal);
        }
        if in_bounds([x, y], PRESET_ENHANCED_BUTTON) {
            return Some(Control::PresetEnhanced);
        }
        if in_bounds([x, y], CLOSE_BUTTON) {
            return Some(Control::Close);
        }
        for row in 0..self.active_tab.rows().len() {
            if in_bounds([x, y], Self::row_left_arrow_bounds(row)) {
                return Some(Control::RowLeft(row));
            }
            if in_bounds([x, y], Self::row_right_arrow_bounds(row)) {
                return Some(Control::RowRight(row));
            }
            if in_bounds([x, y], Self::row_bounds(row)) {
                return Some(Control::RowBody(row));
            }
        }
        None
    }

    fn render_key(&self, settings_generation: u64) -> RenderKey {
        RenderKey {
            settings: self.settings.clone(),
            active_tab: self.active_tab,
            selected: self.selected,
            hovered: self.hovered,
            pressed: self.pressed,
            save_error: self.save_error.clone(),
            saved_notice: self.saved_notice,
            last_next_launch_only: self.last_next_launch_only,
            controller_device: self.controller_device.clone(),
            controller_active: self.controller_active,
            settings_generation,
        }
    }

    /// Build the 2D UI surfaces for the overlay (pure CPU, testable without GPU).
    pub fn build_surfaces(&self, fonts: &OverlayFonts<'_>) -> Result<Vec<Surface>, String> {
        let mut art = Surface::solid();
        // Translucent dim backdrop over menus or live city.
        art.rect([0., 0., 640., 480.], [0x8c050814; 4]);
        // Main card body and crisp frame.
        let [pl, pt, pr, pb] = PANEL_BOUNDS;
        art.rect([pl, pt, pr, pb], [0xf40b1222; 4]);
        draw_border(&mut art, PANEL_BOUNDS, 0xff435f84);
        // Header bar gradient.
        art.rect(
            [pl + 1., pt + 1., pr - 1., pt + 33.],
            [0xff5c1594, 0xff5c1594, 0xff290a4d, 0xff290a4d],
        );
        art.rect([pl + 1., pt + 33., pr - 1., pt + 34.], [0xff6d44a8; 4]);

        let mut title = fonts.title.to_vec();
        let mut body = fonts.body.to_vec();
        let mut small = fonts.small.to_vec();

        draw_ascii_style9(
            &mut title,
            fonts.title_tab,
            "Engine Settings",
            [pl + 12., pt + 2., pl + 275., pt + 32.],
            0xffffffff,
        )?;
        draw_ascii_style9(
            &mut small,
            fonts.small_tab,
            &format!("{SHORTCUT_LABEL}  -  F3: FPS  -  F8: Mute"),
            [pr - 270., pt + 7., pr - 12., pt + 27.],
            0xffd4c2f5,
        )?;

        // Tab strip.
        for tab in SettingsTab::ALL {
            let bounds = tab.bounds();
            let active = tab == self.active_tab;
            let hovered = self.hovered == Some(Control::Tab(tab));
            let pressed = self.pressed == Some(Control::Tab(tab));
            let base = if active { 0xff2b476e } else { 0xff162238 };
            let fill = button_color(base, hovered && !active, pressed);
            art.rect(bounds, [fill; 4]);
            draw_border(
                &mut art,
                bounds,
                if active {
                    0xff3afd87
                } else if hovered {
                    0xff6b8bb5
                } else {
                    0xff334966
                },
            );
            if active {
                art.rect(
                    [bounds[0] + 1., bounds[3] - 2., bounds[2] - 1., bounds[3]],
                    [0xff3afd87; 4],
                );
            }
            let text_color = if active { 0xffffffff } else { 0xffcbd5e1 };
            draw_ascii_style9(&mut body, fonts.body_tab, tab.label(), bounds, text_color)?;
        }

        // Active tab rows.
        for (index, row) in self.active_tab.rows().iter().copied().enumerate() {
            let bounds = Self::row_bounds(index);
            let [l, t, _, b] = bounds;
            let selected = self.selected == index;
            if selected {
                art.rect(bounds, [0xe6243b5c; 4]);
                art.rect([l, t, l + 3., b], [0xff3afd87; 4]);
            } else if index % 2 == 0 {
                art.rect(bounds, [0x22ffffff; 4]);
            } else {
                art.rect(bounds, [0x0cffffff; 4]);
            }

            // Left / right value steppers.
            let left_bounds = Self::row_left_arrow_bounds(index);
            let right_bounds = Self::row_right_arrow_bounds(index);
            let left_bg = stepper_color(
                self.hovered == Some(Control::RowLeft(index)),
                self.pressed == Some(Control::RowLeft(index)),
                selected,
            );
            let right_bg = stepper_color(
                self.hovered == Some(Control::RowRight(index)),
                self.pressed == Some(Control::RowRight(index)),
                selected,
            );
            art.rect(left_bounds, [left_bg; 4]);
            art.rect(right_bounds, [right_bg; 4]);

            // Subtle meter fill inside volume rows for immediate visual feedback.
            if let Some(fill_ratio) = row.volume_fill(&self.settings) {
                let meter_l = VALUE_BOUNDS_X[0] + 4.;
                let meter_r = VALUE_BOUNDS_X[1] - 4.;
                let meter_t = t + 3.;
                let meter_b = b - 3.;
                art.rect([meter_l, meter_t, meter_r, meter_b], [0x50111a2e; 4]);
                let fill_w = (meter_r - meter_l) * fill_ratio.clamp(0., 1.);
                if fill_w > 0.5 {
                    let bar_color = if self.settings.audio_muted {
                        0x7064748b
                    } else if selected {
                        0x883afd87
                    } else {
                        0x6622c55e
                    };
                    art.rect(
                        [meter_l, meter_t, meter_l + fill_w, meter_b],
                        [bar_color; 4],
                    );
                }
            }

            let label_color = if selected { 0xff3afd87 } else { 0xff9be7c4 };
            draw_ascii_left(
                &mut body,
                fonts.body_tab,
                row.label(),
                [l + 8., t + 3., LEFT_ARROW_BOUNDS_X[0] - 6., b - 2.],
                label_color,
            )?;
            draw_ascii_style9(&mut body, fonts.body_tab, "<", left_bounds, 0xffffffff)?;
            let value = row.display_value(&self.settings);
            let value_color = if selected { 0xffffffff } else { 0xffe2e8f0 };
            draw_ascii_style9(
                &mut body,
                fonts.body_tab,
                &value,
                [VALUE_BOUNDS_X[0], t, VALUE_BOUNDS_X[1], b],
                value_color,
            )?;
            draw_ascii_style9(&mut body, fonts.body_tab, ">", right_bounds, 0xffffffff)?;

            let (tag_text, tag_color) = match row.timing() {
                ApplyTiming::Preset => ("Preset", 0xffcbd5e1),
                ApplyTiming::Live => ("Live", 0xff6ee7b7),
                ApplyTiming::NextLaunch => ("Next launch", 0xff7dd3fc),
            };
            draw_ascii_style9(
                &mut small,
                fonts.small_tab,
                tag_text,
                [TAG_BOUNDS_X[0], t, TAG_BOUNDS_X[1], b],
                tag_color,
            )?;
        }

        // Contextual tip strip on spacious tabs.
        match self.active_tab {
            SettingsTab::Controls => {
                let tip_bounds = [ROW_LEFT, 328., ROW_RIGHT, 358.];
                art.rect(tip_bounds, [0x441c2c47; 4]);
                draw_border(&mut art, tip_bounds, 0xff334966);
                draw_ascii_style9(
                    &mut small,
                    fonts.small_tab,
                    "Alt+M toggles Modern Camera live  -  Speed & Edge Scroll apply in Modern mode",
                    [
                        tip_bounds[0] + 8.,
                        tip_bounds[1] + 5.,
                        tip_bounds[2] - 8.,
                        tip_bounds[3] - 5.,
                    ],
                    0xffcbd5e1,
                )?;
            }
            SettingsTab::Audio => {
                let tip_bounds = [ROW_LEFT, 212., ROW_RIGHT, 244.];
                art.rect(tip_bounds, [0x441c2c47; 4]);
                draw_border(&mut art, tip_bounds, 0xff334966);
                let tip = if self.settings.audio_muted {
                    "Audio is muted  -  Press F8 or Alt+Shift+M to unmute"
                } else {
                    "Quick mute: F8 or Alt+Shift+M  -  Volume changes apply live"
                };
                draw_ascii_style9(
                    &mut small,
                    fonts.small_tab,
                    tip,
                    [
                        tip_bounds[0] + 8.,
                        tip_bounds[1] + 6.,
                        tip_bounds[2] - 8.,
                        tip_bounds[3] - 6.,
                    ],
                    if self.settings.audio_muted {
                        0xfffbbf24
                    } else {
                        0xffcbd5e1
                    },
                )?;
            }
            SettingsTab::Controller => {
                let card = [ROW_LEFT, 212., ROW_RIGHT, 381.];
                art.rect(card, [0x4c16233a; 4]);
                draw_border(&mut art, card, 0xff3b5478);
                // Live device status header strip.
                art.rect([ROW_LEFT + 1., 213., ROW_RIGHT - 1., 234.], [0x901e2e4a; 4]);
                art.rect([ROW_LEFT + 1., 234., ROW_RIGHT - 1., 235.], [0xff334966; 4]);
                let (status_text, status_color) = match &self.controller_device {
                    Some(name) => (format!("Connected: {name}"), 0xff6ee7b7),
                    None => (
                        "No controller detected  -  Connect Xbox / Gamepad via Bluetooth or USB"
                            .into(),
                        0xffcbd5e1,
                    ),
                };
                draw_ascii_style9(
                    &mut small,
                    fonts.small_tab,
                    &status_text,
                    [ROW_LEFT + 8., 215., ROW_RIGHT - 8., 233.],
                    status_color,
                )?;

                // Two-column native button reference guide.
                const LEFT_COL: [(&str, BadgeTone, &str); 6] = [
                    ("LS", BadgeTone::Neutral, "Move Cursor (Magnetic)"),
                    ("RS", BadgeTone::Neutral, "Pan City Camera / Scroll"),
                    ("LB/RB", BadgeTone::Neutral, "Orbit Camera / Tabs"),
                    ("LT/RT", BadgeTone::Neutral, "Zoom Out / Zoom In"),
                    ("D-Pad", BadgeTone::Neutral, "Speed / Grid Snap / Nav"),
                    ("L3/R3", BadgeTone::Neutral, "Center / Peek Hints"),
                ];
                const RIGHT_COL: [(&str, BadgeTone, &str); 6] = [
                    ("A", BadgeTone::Green, "Select / Click / Bid +"),
                    ("B", BadgeTone::Red, "Back / Cancel / Pass"),
                    ("X", BadgeTone::Blue, "Pause / Build / Bid ++"),
                    ("Y", BadgeTone::Yellow, "City Map / Bid +++"),
                    ("Start", BadgeTone::Neutral, "Game Options (Esc)"),
                    ("View", BadgeTone::Neutral, "Engine Settings"),
                ];
                for (i, (badge, tone, desc)) in LEFT_COL.iter().enumerate() {
                    let y = 240. + i as f32 * 22.5;
                    draw_button_badge(
                        &mut art,
                        &mut small,
                        fonts.small_tab,
                        [ROW_LEFT + 8., y, ROW_LEFT + 54., y + 17.],
                        badge,
                        *tone,
                    )?;
                    draw_ascii_left(
                        &mut small,
                        fonts.small_tab,
                        desc,
                        [ROW_LEFT + 60., y + 2., 314., y + 16.],
                        0xffe2e8f0,
                    )?;
                }
                for (i, (badge, tone, desc)) in RIGHT_COL.iter().enumerate() {
                    let y = 240. + i as f32 * 22.5;
                    draw_button_badge(
                        &mut art,
                        &mut small,
                        fonts.small_tab,
                        [324., y, 370., y + 17.],
                        badge,
                        *tone,
                    )?;
                    draw_ascii_left(
                        &mut small,
                        fonts.small_tab,
                        desc,
                        [376., y + 2., ROW_RIGHT - 8., y + 16.],
                        0xffe2e8f0,
                    )?;
                }
            }
            SettingsTab::Display => {}
        }

        // Action buttons strip.
        for (control, bounds, label, base_color) in [
            (
                Control::ResetOriginal,
                RESET_ORIGINAL_BUTTON,
                "Reset: Original",
                0xff293852,
            ),
            (
                Control::PresetEnhanced,
                PRESET_ENHANCED_BUTTON,
                "Preset: Enhanced",
                0xff37235e,
            ),
            (Control::Close, CLOSE_BUTTON, "Close (Esc)", 0xff1e4238),
        ] {
            let hovered = self.hovered == Some(control);
            let pressed = self.pressed == Some(control);
            let fill = button_color(base_color, hovered, pressed);
            art.rect(bounds, [fill; 4]);
            draw_border(
                &mut art,
                bounds,
                if hovered { 0xff3afd87 } else { 0xff5a7599 },
            );
            draw_ascii_style9(&mut body, fonts.body_tab, label, bounds, 0xffffffff)?;
        }

        // Footer status + key legend.
        let (status_line, status_color) = if let Some(error) = &self.save_error {
            (format!("Couldn't save settings: {error}"), 0xffff7b72)
        } else if self.saved_notice && self.last_next_launch_only {
            ("Saved. Takes effect on next launch.".into(), 0xff7dd3fc)
        } else if self.saved_notice {
            ("Saved. Changes applied live.".into(), 0xff6ee7b7)
        } else {
            (
                "All display, controls, and audio settings apply live.".into(),
                0xffcbd5e1,
            )
        };
        draw_ascii_style9(
            &mut small,
            fonts.small_tab,
            &status_line,
            [pl + 12., 418., pr - 12., 436.],
            status_color,
        )?;
        let legend = if self.controller_active {
            "D-Pad: Move / Change   LB/RB: Switch Tab   A: Toggle   B: Close"
        } else {
            "Tab: Switch tab   Up/Down: Move   Left/Right/Click: Change   Esc/F10: Close"
        };
        draw_ascii_style9(
            &mut small,
            fonts.small_tab,
            legend,
            [pl + 12., 438., pr - 12., 456.],
            0xff94a3b8,
        )?;

        let mut surfaces = vec![art];
        surfaces.extend(title);
        surfaces.extend(body);
        surfaces.extend(small);
        Ok(surfaces)
    }

    /// Draw the Engine Settings overlay when visible, caching its prepared GPU scene
    /// until visual state changes.
    pub fn draw(
        &mut self,
        assets: &SettingsAssets,
        renderer: &Renderer,
        color_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
    ) -> Result<(), String> {
        if !self.visible {
            self.prepared = None;
            return Ok(());
        }
        let key = self.render_key(renderer.settings_generation());
        if self.prepared.as_ref().is_none_or(|(old, _)| *old != key) {
            let surfaces = self.build_surfaces(&assets.overlay_fonts())?;
            let scene = assets.prepare_overlay(renderer, &surfaces)?;
            self.prepared = Some((key, scene));
        }
        if let Some((_, scene)) = &self.prepared {
            renderer.draw_overlay(color_view, depth_view, scene);
        }
        Ok(())
    }
}

pub(crate) fn in_bounds(point: [f32; 2], bounds: [f32; 4]) -> bool {
    point[0] >= bounds[0] && point[0] <= bounds[2] && point[1] >= bounds[1] && point[1] <= bounds[3]
}

pub(crate) fn draw_border(art: &mut Surface, bounds: [f32; 4], color: u32) {
    let [l, t, r, b] = bounds;
    art.rect([l, t, r, t + 1.], [color; 4]);
    art.rect([l, b - 1., r, b], [color; 4]);
    art.rect([l, t, l + 1., b], [color; 4]);
    art.rect([r - 1., t, r, b], [color; 4]);
}

fn stepper_color(hovered: bool, pressed: bool, selected: bool) -> u32 {
    if pressed {
        0xff1b5c4a
    } else if hovered {
        0xff2f6d8c
    } else if selected {
        0xff314e75
    } else {
        0x7026364d
    }
}

pub(crate) fn button_color(base: u32, hovered: bool, pressed: bool) -> u32 {
    let shift: i32 = if pressed {
        -18
    } else if hovered {
        26
    } else {
        0
    };
    let a = base & 0xff00_0000;
    let r = (((base >> 16) & 0xff) as i32 + shift).clamp(0, 255) as u32;
    let g = (((base >> 8) & 0xff) as i32 + shift).clamp(0, 255) as u32;
    let b = ((base & 0xff) as i32 + shift).clamp(0, 255) as u32;
    a | (r << 16) | (g << 8) | b
}

fn encode_ascii(text: &str) -> Vec<u8> {
    text.bytes()
        .take(100)
        .map(|byte| {
            if (32..=126).contains(&byte) {
                byte - 32
            } else {
                b'?' - 32
            }
        })
        .collect()
}

pub(crate) fn draw_ascii_style9(
    pages: &mut [Surface],
    tab: &[u8],
    text: &str,
    bounds: [f32; 4],
    color: u32,
) -> Result<(), String> {
    let encoded = crate::ui::supported_text(tab, &encode_ascii(text))?;
    crate::ui::text_widget_style9(pages, tab, &encoded, bounds, color)
}

fn draw_ascii_left(
    pages: &mut [Surface],
    tab: &[u8],
    text: &str,
    bounds: [f32; 4],
    color: u32,
) -> Result<(), String> {
    let encoded = crate::ui::supported_text(tab, &encode_ascii(text))?;
    crate::ui::text_fit_with_scale(pages, tab, &encoded, bounds, false, color, 1.)
}

fn cycle_slice<T: Copy + PartialEq>(current: T, values: &[T], direction: i32) -> T {
    let index = values.iter().position(|&v| v == current);
    let index = index.map_or(if direction < 0 { values.len() - 1 } else { 0 }, |i| {
        (i as i32 + direction).rem_euclid(values.len() as i32) as usize
    });
    values[index]
}

fn cycle_stepped_u8(current: u8, values: &[u8], direction: i32) -> u8 {
    if let Some(index) = values.iter().position(|&v| v == current) {
        let next = (index as i32 + direction).rem_euclid(values.len() as i32) as usize;
        return values[next];
    }
    if direction < 0 {
        values
            .iter()
            .rev()
            .copied()
            .find(|&v| v < current)
            .unwrap_or(*values.last().unwrap())
    } else {
        values
            .iter()
            .copied()
            .find(|&v| v > current)
            .unwrap_or(values[0])
    }
}

fn cycle_stepped_u16(current: u16, values: &[u16], direction: i32) -> u16 {
    if let Some(index) = values.iter().position(|&v| v == current) {
        let next = (index as i32 + direction).rem_euclid(values.len() as i32) as usize;
        return values[next];
    }
    if direction < 0 {
        values
            .iter()
            .rev()
            .copied()
            .find(|&v| v < current)
            .unwrap_or(*values.last().unwrap())
    } else {
        values
            .iter()
            .copied()
            .find(|&v| v > current)
            .unwrap_or(values[0])
    }
}

fn cycle_f32(current: f32, values: &[f32], direction: i32) -> f32 {
    let index = values.iter().position(|&v| (v - current).abs() < 1e-4);
    let index = index.map_or(if direction < 0 { values.len() - 1 } else { 0 }, |i| {
        (i as i32 + direction).rem_euclid(values.len() as i32) as usize
    });
    values[index]
}

fn cycle_render_scale(current: RenderScale, direction: i32) -> RenderScale {
    let index = RENDER_SCALE_CHOICES
        .iter()
        .position(|&candidate| match (candidate, current) {
            (RenderScale::Native, RenderScale::Native)
            | (RenderScale::Fixed, RenderScale::Fixed) => true,
            (RenderScale::Factor(a), RenderScale::Factor(b)) => (a - b).abs() < 1e-4,
            _ => false,
        });
    let index = index.map_or(
        if direction < 0 {
            RENDER_SCALE_CHOICES.len() - 1
        } else {
            0
        },
        |i| (i as i32 + direction).rem_euclid(RENDER_SCALE_CHOICES.len() as i32) as usize,
    );
    RENDER_SCALE_CHOICES[index]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn shared_store(path: &Path) -> storage::Store {
        storage::Store::Shared {
            profile_root: path.parent().unwrap().into(),
            config_path: Ok(path.into()),
        }
    }

    fn center(bounds: [f32; 4]) -> [f32; 2] {
        [(bounds[0] + bounds[2]) * 0.5, (bounds[1] + bounds[3]) * 0.5]
    }

    #[test]
    fn keyboard_navigation_wraps_tabs_and_cycles_every_setting() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-nav");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());
        ui.open();
        assert!(ui.visible());
        assert_eq!(ui.active_tab(), SettingsTab::Display);
        assert_eq!(ui.selected, 0);

        // Wrapping upward on Display tab lands on its last row (Smooth Animations).
        ui.handle_key(KeyAction::Up, &store);
        assert_eq!(ui.selected, SettingsTab::Display.rows().len() - 1);
        assert_eq!(ui.selected_row(), Some(SettingRow::SmoothAnimations));
        ui.handle_key(KeyAction::Down, &store);
        assert_eq!(ui.selected, 0);

        // Tab cycling switches cleanly Display -> Controls -> Audio -> Controller -> Display.
        ui.handle_key(KeyAction::NextTab, &store);
        assert_eq!(ui.active_tab(), SettingsTab::Controls);
        assert_eq!(ui.selected, 0);
        ui.handle_key(KeyAction::NextTab, &store);
        assert_eq!(ui.active_tab(), SettingsTab::Audio);
        assert_eq!(ui.selected, 0);
        ui.handle_key(KeyAction::NextTab, &store);
        assert_eq!(ui.active_tab(), SettingsTab::Controller);
        assert_eq!(ui.selected, 0);
        ui.handle_key(KeyAction::NextTab, &store);
        assert_eq!(ui.active_tab(), SettingsTab::Display);
        ui.handle_key(KeyAction::PrevTab, &store);
        assert_eq!(ui.active_tab(), SettingsTab::Controller);

        // Verify every row appears on exactly one tab and covers all 30 settings.
        let total_tab_rows: usize = SettingsTab::ALL.iter().map(|t| t.rows().len()).sum();
        assert_eq!(total_tab_rows, SettingRow::ALL.len());
        assert_eq!(SettingRow::ALL.len(), 30);

        // Verify exact cycle lengths for every non-preset row across all 4 tabs.
        for (row, expected_count) in [
            (SettingRow::WindowMode, 2),
            (SettingRow::WindowSize, WINDOW_SIZE_CHOICES.len()),
            (SettingRow::FrameLayout, FRAME_LAYOUT_CHOICES.len()),
            (SettingRow::FpsCap, FPS_CAP_CHOICES.len()),
            (SettingRow::RenderScale, RENDER_SCALE_CHOICES.len()),
            (SettingRow::Msaa, 4),
            (SettingRow::PostAa, 2),
            (SettingRow::Anisotropy, 5),
            (SettingRow::PresentFilter, 3),
            (SettingRow::UiFilter, 2),
            (SettingRow::SmoothAnimations, 2),
            (SettingRow::DrawDistance, 4),
            (SettingRow::Fog, 2),
            (SettingRow::TextureOverrides, 2),
            (SettingRow::FpsOverlay, 2),
            (SettingRow::TurboSpeed, 2),
            (SettingRow::ModernCamera, 2),
            (SettingRow::CameraSpeed, CAMERA_SPEED_CHOICES.len()),
            (SettingRow::EdgeScroll, 2),
            (SettingRow::SkipSplash, 2),
            (SettingRow::MasterVolume, VOLUME_CHOICES.len()),
            (SettingRow::MusicVolume, VOLUME_CHOICES.len()),
            (SettingRow::SfxVolume, VOLUME_CHOICES.len()),
            (SettingRow::AudioMuted, 2),
            (SettingRow::ControllerEnabled, 2),
            (SettingRow::ControllerHints, CONTROLLER_HINTS_CHOICES.len()),
            (
                SettingRow::ControllerCursorSpeed,
                CURSOR_SPEED_CHOICES.len(),
            ),
            (
                SettingRow::ControllerCameraSpeed,
                CAMERA_SPEED_CHOICES.len(),
            ),
            (SettingRow::ControllerMagnetism, 2),
        ] {
            ui.settings = RenderSettings::original();
            ui.select_row(row);
            assert_eq!(ui.selected_row(), Some(row));
            let initial = row.display_value(&ui.settings);
            for _ in 0..expected_count {
                ui.handle_key(KeyAction::Right, &store);
            }
            assert_eq!(row.display_value(&ui.settings), initial, "{row:?}");
            ui.handle_key(KeyAction::Left, &store);
            ui.handle_key(KeyAction::Confirm, &store);
            assert_eq!(row.display_value(&ui.settings), initial, "{row:?}");
        }
    }

    #[test]
    fn mouse_clicks_tabs_steppers_buttons_and_close_immediately_save() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-mouse");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());
        ui.open();

        // Unchanged visit creates no file.
        ui.close(&store).unwrap();
        assert!(!path.exists());

        ui.open();
        // Click right stepper on FrameLayout (Display tab).
        let fl_row = SettingRow::FrameLayout.tab_index();
        ui.pointer(Some(center(EngineSettingsUi::row_right_arrow_bounds(
            fl_row,
        ))));
        ui.mouse_left(true, &store);
        assert_eq!(ui.settings.frame_layout, FrameLayout::Stretch);
        let apply = ui.mouse_left(false, &store);
        assert_eq!(ui.settings.frame_layout, FrameLayout::Pillarbox);
        assert_eq!(apply.frame_layout, Some(FrameLayout::Pillarbox));
        assert!(apply.has_live_change());
        assert!(!apply.needs_next_launch);
        assert!(path.is_file(), "saved immediately on change");
        assert_eq!(
            storage::load(&scratch.0, &path).unwrap().frame_layout,
            FrameLayout::Pillarbox
        );

        // Click left stepper returns to Stretch.
        ui.pointer(Some(center(EngineSettingsUi::row_left_arrow_bounds(
            fl_row,
        ))));
        ui.mouse_left(true, &store);
        ui.mouse_left(false, &store);
        assert_eq!(ui.settings.frame_layout, FrameLayout::Stretch);

        // Click Audio tab via mouse and step Master Volume down from 100% -> 90%.
        ui.pointer(Some(center(EngineSettingsUi::tab_bounds(
            SettingsTab::Audio,
        ))));
        ui.mouse_left(true, &store);
        ui.mouse_left(false, &store);
        assert_eq!(ui.active_tab(), SettingsTab::Audio);
        let master_row = SettingRow::MasterVolume.tab_index();
        ui.pointer(Some(center(EngineSettingsUi::row_left_arrow_bounds(
            master_row,
        ))));
        ui.mouse_left(true, &store);
        let vol_apply = ui.mouse_left(false, &store);
        assert_eq!(ui.settings.master_volume, 90);
        assert_eq!(vol_apply.master_volume, Some(90));
        assert!(vol_apply.audio_mixer_changed());
        assert!(!vol_apply.needs_next_launch);

        // Restore Master Volume to 100% before verifying Enhanced/Original presets.
        ui.pointer(Some(center(EngineSettingsUi::row_right_arrow_bounds(
            master_row,
        ))));
        ui.mouse_left(true, &store);
        ui.mouse_left(false, &store);
        assert_eq!(ui.settings.master_volume, 100);

        // Click Enhanced preset button.
        ui.pointer(Some(center(PRESET_ENHANCED_BUTTON)));
        ui.mouse_left(true, &store);
        let enhanced_apply = ui.mouse_left(false, &store);
        assert_eq!(ui.settings, RenderSettings::enhanced());
        assert_eq!(enhanced_apply.frame_layout, Some(FrameLayout::Widescreen));
        assert_eq!(enhanced_apply.msaa, Some(4));
        assert_eq!(enhanced_apply.anisotropy, Some(16));
        assert_eq!(
            enhanced_apply.present_filter,
            Some(PresentFilter::SharpBilinear)
        );
        assert_eq!(enhanced_apply.ui_filter, Some(UiFilter::Mmpx2x));
        assert_eq!(enhanced_apply.texture_overrides, Some(false));
        assert!(!enhanced_apply.needs_next_launch);

        // Click Reset: Original button.
        ui.pointer(Some(center(RESET_ORIGINAL_BUTTON)));
        ui.mouse_left(true, &store);
        let reset_apply = ui.mouse_left(false, &store);
        assert_eq!(ui.settings, RenderSettings::original());
        assert_eq!(reset_apply.frame_layout, Some(FrameLayout::Stretch));
        assert_eq!(reset_apply.msaa, Some(1));
        assert_eq!(reset_apply.present_filter, Some(PresentFilter::Linear));
        assert_eq!(reset_apply.texture_overrides, Some(false));
        assert!(!reset_apply.needs_next_launch);
        assert_eq!(
            storage::load(&scratch.0, &path).unwrap(),
            RenderSettings::original()
        );

        // Click Close button.
        ui.pointer(Some(center(CLOSE_BUTTON)));
        ui.mouse_left(true, &store);
        ui.mouse_left(false, &store);
        assert!(!ui.visible());
    }

    #[test]
    fn changing_the_graphics_preset_keeps_the_players_camera_feel_and_fps_cap() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-preset-prefs");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());
        ui.open();
        ui.cycle_row(SettingRow::FpsCap, 1, &store);
        ui.cycle_row(SettingRow::CameraSpeed, 1, &store);
        ui.cycle_row(SettingRow::EdgeScroll, 1, &store);
        let (cap, speed, edge) = (
            ui.settings.fps_cap,
            ui.settings.camera_speed,
            ui.settings.edge_scroll,
        );
        assert_eq!((cap, speed, edge), (FpsCap::Cap60, 125, false));
        let kept = |ui: &EngineSettingsUi| {
            (
                ui.settings.fps_cap,
                ui.settings.camera_speed,
                ui.settings.edge_scroll,
            )
        };

        // The Preset row, round the whole way and back, and the Enhanced button.
        // (Choosing an FPS cap or camera row made the preset Custom.)
        assert_eq!(ui.settings.preset, Preset::Custom);
        ui.cycle_row(SettingRow::Preset, 1, &store);
        assert_eq!(ui.settings.preset, Preset::Original);
        assert_eq!(kept(&ui), (cap, speed, edge));
        ui.cycle_row(SettingRow::Preset, 1, &store);
        assert_eq!(ui.settings.preset, Preset::Enhanced);
        assert_eq!(kept(&ui), (cap, speed, edge));
        ui.cycle_row(SettingRow::Preset, -1, &store);
        assert_eq!(ui.settings.preset, Preset::Original);
        assert_eq!(kept(&ui), (cap, speed, edge));
        ui.apply_enhanced_preset(&store);
        assert_eq!(ui.settings.preset, Preset::Enhanced);
        assert_eq!(kept(&ui), (cap, speed, edge));
        assert_eq!(storage::load(&scratch.0, &path).unwrap().fps_cap, cap);
        // The graphics did change with the preset.
        assert_eq!(
            ui.settings.anisotropy,
            RenderSettings::enhanced().anisotropy
        );

        // Reset: Original is the one control that puts them back.
        ui.reset_to_original(&store);
        assert_eq!(
            kept(&ui),
            (FpsCap::Vsync, RenderSettings::original().camera_speed, true)
        );
    }

    #[test]
    fn live_apply_signals_audio_camera_fpscap_and_mute_round_trip() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-live");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());

        // Global F3 & F8 toggles work while overlay is closed and preserve graphics preset.
        assert!(!ui.visible());
        let fps = ui.toggle_fps_overlay(&store);
        assert_eq!(fps.show_fps_overlay, Some(true));
        assert_eq!(ui.settings.preset, Preset::Original);

        let mute = ui.toggle_audio_muted(&store);
        assert_eq!(mute.audio_muted, Some(true));
        assert!(mute.audio_mixer_changed());
        assert!(!mute.needs_next_launch);
        assert_eq!(ui.settings.preset, Preset::Original);
        let reloaded = storage::load(&scratch.0, &path).unwrap();
        assert!(reloaded.show_fps_overlay);
        assert!(reloaded.audio_muted);
        assert_eq!(reloaded.preset, Preset::Original);

        // Open overlay and adjust FPS Cap, Camera Speed, Edge Scroll, and Audio sliders.
        ui.open();
        let cap = ui.cycle_row(SettingRow::FpsCap, 1, &store);
        assert_eq!(cap.fps_cap, Some(FpsCap::Cap60));
        assert!(!cap.needs_next_launch);

        let spd = ui.cycle_row(SettingRow::CameraSpeed, 1, &store);
        assert_eq!(spd.camera_speed, Some(125));
        assert!(!spd.needs_next_launch);

        let edge = ui.cycle_row(SettingRow::EdgeScroll, 1, &store);
        assert_eq!(edge.edge_scroll, Some(false));
        assert!(!edge.needs_next_launch);

        let music = ui.cycle_row(SettingRow::MusicVolume, -1, &store);
        assert_eq!(music.music_volume, Some(90));
        let sfx = ui.cycle_row(SettingRow::SfxVolume, -1, &store);
        assert_eq!(sfx.sfx_volume, Some(90));

        // Resetting to Original resets fps_cap/camera_speed/edge_scroll while keeping
        // host window, HUD, and audio mixer preferences intact.
        let reset = ui.reset_to_original(&store);
        assert_eq!(ui.settings.preset, Preset::Original);
        assert_eq!(ui.settings.fps_cap, FpsCap::Vsync);
        assert_eq!(ui.settings.camera_speed, 100);
        assert!(ui.settings.edge_scroll);
        assert_eq!(reset.fps_cap, Some(FpsCap::Vsync));
        assert_eq!(reset.camera_speed, Some(100));
        assert_eq!(reset.edge_scroll, Some(true));
        assert!(ui.settings.show_fps_overlay);
        assert!(ui.settings.audio_muted);
        assert_eq!(ui.settings.music_volume, 90);
        assert_eq!(ui.settings.sfx_volume, 90);
        assert_eq!(storage::load(&scratch.0, &path).unwrap(), ui.settings);
    }

    #[test]
    fn build_surfaces_fits_within_logical_canvas_with_no_overlap_on_every_tab() {
        let title = vec![Surface::solid(); 2];
        let title_tab = crate::ui::synthetic_text_font(11, 14);
        let body = vec![Surface::solid(); 2];
        let body_tab = crate::ui::synthetic_text_font(7, 10);
        let small = vec![Surface::solid(); 2];
        let small_tab = crate::ui::synthetic_text_font(4, 7);
        let fonts = OverlayFonts {
            title: &title,
            title_tab: &title_tab,
            body: &body,
            body_tab: &body_tab,
            small: &small,
            small_tab: &small_tab,
        };
        let mut ui = EngineSettingsUi::new(RenderSettings::enhanced(), RenderSettings::original());
        ui.open();

        // Tab strip stays cleanly below header and above row 0 without horizontal overlap.
        for window_pair in SettingsTab::ALL.windows(2) {
            let left = window_pair[0].bounds();
            let right = window_pair[1].bounds();
            assert!(left[2] < right[0], "tabs overlap horizontally");
        }
        for tab in SettingsTab::ALL {
            ui.set_tab(tab);
            let surfaces = ui.build_surfaces(&fonts).unwrap();
            assert!(!surfaces.is_empty());
            assert!(!surfaces[0].vertices.is_empty());
            assert!(surfaces[1..].iter().any(|s| !s.vertices.is_empty()));

            let tb = tab.bounds();
            assert!(PANEL_BOUNDS[1] + 34. < tb[1], "{tab:?} overlaps header");
            let first_row = EngineSettingsUi::row_bounds(0);
            assert!(tb[3] < first_row[1], "{tab:?} row 0 overlaps tabs");
            for index in 1..tab.rows().len() {
                let prev = EngineSettingsUi::row_bounds(index - 1);
                let curr = EngineSettingsUi::row_bounds(index);
                assert!(
                    prev[3] < curr[1],
                    "{tab:?} row {index} overlaps previous row"
                );
            }
            let last_row = EngineSettingsUi::row_bounds(tab.rows().len() - 1);
            assert!(
                last_row[3] < RESET_ORIGINAL_BUTTON[1],
                "{tab:?} last row overflows into action buttons"
            );
        }
        const { assert!(CLOSE_BUTTON[3] < 418.) };
        const { assert!(456. < PANEL_BOUNDS[3]) };
    }

    #[test]
    fn turbo_speed_and_modern_camera_toggles_persist_and_live_apply() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-turbo-camera");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());
        ui.open();

        assert_eq!(SettingRow::TurboSpeed.timing(), ApplyTiming::Live);
        assert_eq!(SettingRow::ModernCamera.timing(), ApplyTiming::Live);
        assert_eq!(SettingRow::TurboSpeed.display_value(&ui.settings), "Off");
        assert_eq!(SettingRow::ModernCamera.display_value(&ui.settings), "Off");

        // Switch to Controls & Sim tab and click Turbo Speed right stepper.
        ui.set_tab(SettingsTab::Controls);
        let turbo_row = SettingRow::TurboSpeed.tab_index();
        ui.pointer(Some(center(EngineSettingsUi::row_right_arrow_bounds(
            turbo_row,
        ))));
        ui.mouse_left(true, &store);
        let turbo_on = ui.mouse_left(false, &store);
        assert!(ui.settings.turbo_speed);
        assert_eq!(SettingRow::TurboSpeed.display_value(&ui.settings), "On");
        assert_eq!(turbo_on.turbo_speed, Some(true));
        assert!(turbo_on.has_live_change());
        assert!(!turbo_on.needs_next_launch);
        assert!(storage::load(&scratch.0, &path).unwrap().turbo_speed);

        // Toggle Modern Camera via keyboard confirmation in F10.
        ui.select_row(SettingRow::ModernCamera);
        let cam_on = ui.handle_key(KeyAction::Confirm, &store);
        assert!(ui.settings.modern_camera);
        assert_eq!(SettingRow::ModernCamera.display_value(&ui.settings), "On");
        assert_eq!(cam_on.modern_camera, Some(true));
        assert!(cam_on.has_live_change());
        assert!(!cam_on.needs_next_launch);
        let reloaded = storage::load(&scratch.0, &path).unwrap();
        assert!(reloaded.turbo_speed);
        assert!(reloaded.modern_camera);

        // Toggle both back off and verify immediate persistence + live apply.
        let cam_off = ui.cycle_row(SettingRow::ModernCamera, -1, &store);
        assert_eq!(cam_off.modern_camera, Some(false));
        assert!(!ui.settings.modern_camera);
        let turbo_off = ui.cycle_row(SettingRow::TurboSpeed, -1, &store);
        assert_eq!(turbo_off.turbo_speed, Some(false));
        assert!(!ui.settings.turbo_speed);
        let reloaded = storage::load(&scratch.0, &path).unwrap();
        assert!(!reloaded.turbo_speed);
        assert!(!reloaded.modern_camera);

        // Re-enable both, then Reset: Original emits live-apply false for both and persists.
        ui.cycle_row(SettingRow::TurboSpeed, 1, &store);
        ui.cycle_row(SettingRow::ModernCamera, 1, &store);
        assert!(ui.settings.turbo_speed && ui.settings.modern_camera);
        let reset = ui.reset_to_original(&store);
        assert!(!ui.settings.turbo_speed && !ui.settings.modern_camera);
        assert_eq!(reset.turbo_speed, Some(false));
        assert_eq!(reset.modern_camera, Some(false));
        let reloaded = storage::load(&scratch.0, &path).unwrap();
        assert!(!reloaded.turbo_speed && !reloaded.modern_camera);
    }

    #[test]
    fn alt_m_and_fullscreen_hotkeys_keep_the_panel_and_saved_settings_in_step() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-hotkey-sync");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());

        let on = ui.toggle_modern_camera(&store);
        assert_eq!(on.modern_camera, Some(true));
        assert!(ui.settings.modern_camera);
        assert_eq!(SettingRow::ModernCamera.display_value(&ui.settings), "On");
        assert!(storage::load(&scratch.0, &path).unwrap().modern_camera);
        let off = ui.toggle_modern_camera(&store);
        assert_eq!(off.modern_camera, Some(false));
        assert!(!ui.settings.modern_camera);
        assert!(!storage::load(&scratch.0, &path).unwrap().modern_camera);

        assert_eq!(ui.settings.window_mode, WindowMode::Windowed);
        let full = ui.sync_window_mode(WindowMode::Borderless, &store);
        assert_eq!(full.window_mode, Some(WindowMode::Borderless));
        assert_eq!(ui.settings.window_mode, WindowMode::Borderless);
        assert_eq!(
            storage::load(&scratch.0, &path).unwrap().window_mode,
            WindowMode::Borderless
        );
        let back = ui.sync_window_mode(WindowMode::Windowed, &store);
        assert_eq!(back.window_mode, Some(WindowMode::Windowed));
        assert_eq!(
            storage::load(&scratch.0, &path).unwrap().window_mode,
            WindowMode::Windowed
        );
        // Reporting the mode it already shows changes nothing.
        assert_eq!(
            ui.sync_window_mode(WindowMode::Windowed, &store)
                .window_mode,
            None
        );
    }

    #[test]
    fn smooth_animations_row_lives_on_display_tab_toggles_persists_and_live_applies() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-smooth");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());
        ui.open();

        assert_eq!(SettingRow::SmoothAnimations.label(), "Smooth Animations");
        assert_eq!(SettingRow::SmoothAnimations.tab(), SettingsTab::Display);
        assert!(
            SettingsTab::Display
                .rows()
                .contains(&SettingRow::SmoothAnimations)
        );
        assert_eq!(SettingRow::SmoothAnimations.timing(), ApplyTiming::Live);
        assert_eq!(
            SettingRow::SmoothAnimations.display_value(&ui.settings),
            "Off"
        );

        // Click the row's right stepper on the Display tab.
        ui.set_tab(SettingsTab::Display);
        let row = SettingRow::SmoothAnimations.tab_index();
        ui.pointer(Some(center(EngineSettingsUi::row_right_arrow_bounds(row))));
        ui.mouse_left(true, &store);
        let on = ui.mouse_left(false, &store);
        assert!(ui.settings.smooth_animations);
        assert_eq!(ui.settings.preset, Preset::Custom);
        assert_eq!(
            SettingRow::SmoothAnimations.display_value(&ui.settings),
            "On"
        );
        assert_eq!(on.smooth_animations, Some(true));
        assert!(on.has_live_change());
        assert!(!on.needs_next_launch);
        assert!(storage::load(&scratch.0, &path).unwrap().smooth_animations);

        // Keyboard confirm toggles it back off and persists.
        ui.select_row(SettingRow::SmoothAnimations);
        let off = ui.handle_key(KeyAction::Confirm, &store);
        assert_eq!(off.smooth_animations, Some(false));
        assert!(!storage::load(&scratch.0, &path).unwrap().smooth_animations);

        // Presets carry the default: Enhanced is on, Original is off.
        let enhanced = ui.apply_enhanced_preset(&store);
        assert_eq!(enhanced.smooth_animations, Some(true));
        assert!(storage::load(&scratch.0, &path).unwrap().smooth_animations);
        let reset = ui.reset_to_original(&store);
        assert_eq!(reset.smooth_animations, Some(false));
        assert!(!storage::load(&scratch.0, &path).unwrap().smooth_animations);
    }

    #[test]
    fn save_failure_retains_edits_and_retries_on_close() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-save-retry");
        let path = scratch.0.join("config.json");
        std::fs::create_dir(&path).unwrap();
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());
        ui.open();

        // Attempt an edit while target config path is an unreadable directory.
        let apply = ui.cycle_row(SettingRow::Fog, 1, &store);
        assert_eq!(apply.fog, Some(false));
        assert!(!ui.settings.fog);
        assert!(ui.save_error.is_some());

        // Closing while dirty retries save and stays open when retry still fails.
        assert!(ui.close(&store).is_err());
        assert!(ui.visible());
        assert!(!ui.settings.fog);

        // Once the path is writable again, close succeeds and writes the saved state.
        std::fs::remove_dir(&path).unwrap();
        ui.close(&store).unwrap();
        assert!(!ui.visible());
        assert!(ui.save_error.is_none());
        assert!(!storage::load(&scratch.0, &path).unwrap().fog);
    }

    #[test]
    fn right_click_reverse_cycles_and_drag_off_cancels_press() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-rclick");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());
        ui.open();

        let msaa_row = SettingRow::Msaa.tab_index();
        let body_point = center(EngineSettingsUi::row_bounds(msaa_row));
        ui.pointer(Some(body_point));
        ui.mouse_right(true, &store);
        assert_eq!(ui.settings.msaa, 1);
        ui.mouse_right(false, &store);
        assert_eq!(ui.settings.msaa, 8);

        // Press on row, drag outside, release -> no change.
        ui.mouse_left(true, &store);
        ui.pointer(None);
        ui.mouse_left(false, &store);
        assert_eq!(ui.settings.msaa, 8);
    }

    #[test]
    fn widescreen_layout_is_selectable_persisted_and_aligned_with_overlays() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-widescreen");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());
        ui.open();

        // Cycle FrameLayout forward to Widescreen (Stretch -> Pillarbox -> Aspect -> Widescreen).
        ui.select_row(SettingRow::FrameLayout);
        assert_eq!(
            SettingRow::FrameLayout.display_value(&ui.settings),
            "Stretch"
        );
        for expected in [
            (FrameLayout::Pillarbox, "Pillarbox"),
            (FrameLayout::Aspect, "Aspect"),
            (FrameLayout::Widescreen, "Widescreen"),
        ] {
            let apply = ui.handle_key(KeyAction::Right, &store);
            assert_eq!(ui.settings.frame_layout, expected.0);
            assert_eq!(
                SettingRow::FrameLayout.display_value(&ui.settings),
                expected.1
            );
            assert_eq!(apply.frame_layout, Some(expected.0));
            assert!(!apply.needs_next_launch);
        }
        assert_eq!(
            storage::load(&scratch.0, &path).unwrap().frame_layout,
            FrameLayout::Widescreen
        );

        // Enhanced preset defaults to Widescreen and surfaces its label.
        ui.apply_enhanced_preset(&store);
        assert_eq!(ui.settings.frame_layout, FrameLayout::Widescreen);
        assert_eq!(
            SettingRow::FrameLayout.display_value(&ui.settings),
            "Widescreen"
        );

        // Widescreen pointer mapping matches centered 4:3 UI rect and rejects wings.
        for window in [[1440, 900], [1920, 1080], [3024, 1964], [3440, 1440]] {
            let [ux, uy, uw, uh] = crate::present::ui_rect(window, FrameLayout::Widescreen);
            let close = center(CLOSE_BUTTON);
            let win_x = ux + close[0] * (uw / 640.);
            let win_y = uy + close[1] * (uh / 480.);
            ui.pointer(Some([
                (win_x - ux) / (uw / 640.),
                (win_y - uy) / (uh / 480.),
            ]));
            assert!(ui.hovering_interactive(), "{window:?}");
            // Left and right widescreen wings map outside 0..640 and never trigger controls.
            ui.pointer(Some([(ux * 0.5 - ux) / (uw / 640.), 240.]));
            assert!(!ui.hovering_interactive(), "{window:?} left wing");
            ui.pointer(Some([(ux + uw + ux * 0.5 - ux) / (uw / 640.), 240.]));
            assert!(!ui.hovering_interactive(), "{window:?} right wing");
        }

        // Both the F10 panel and F3 FPS pill stay strictly within the 640x480 logical UI
        // canvas so aspect_ui_viewport never clips either overlay in Widescreen.
        let [pl, pt, pr, pb] = PANEL_BOUNDS;
        assert!(pl >= 0. && pt >= 0. && pr <= 640. && pb <= 480.);
        let [fl, ft, fr, fb] = crate::fps_overlay::PILL_BOUNDS;
        assert!(fl >= 0. && ft >= 0. && fr <= 640. && fb <= 480.);
    }
    #[test]
    fn comma_shortcut_needs_the_platform_modifier_and_a_comma() {
        use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
        let comma_key = PhysicalKey::Code(KeyCode::Comma);
        let typed = Key::Character(",".into());
        let cmd = ModifiersState::SUPER;
        let ctrl = ModifiersState::CONTROL;
        // macOS: Cmd+, only.
        assert!(is_comma_shortcut(comma_key, &typed, cmd, true));
        assert!(!is_comma_shortcut(comma_key, &typed, ctrl, true));
        assert!(!is_comma_shortcut(
            comma_key,
            &typed,
            ModifiersState::empty(),
            true
        ));
        // Windows and Linux: Ctrl+, only.
        assert!(is_comma_shortcut(comma_key, &typed, ctrl, false));
        assert!(!is_comma_shortcut(comma_key, &typed, cmd, false));
        assert!(!is_comma_shortcut(
            comma_key,
            &typed,
            ModifiersState::empty(),
            false
        ));
        // Alt or Shift on top is some other shortcut.
        assert!(!is_comma_shortcut(
            comma_key,
            &typed,
            cmd | ModifiersState::ALT,
            true
        ));
        assert!(!is_comma_shortcut(
            comma_key,
            &typed,
            ctrl | ModifiersState::SHIFT,
            false
        ));
        // Other keys never match, whatever is held.
        let period = Key::Character(".".into());
        assert!(!is_comma_shortcut(
            PhysicalKey::Code(KeyCode::Period),
            &period,
            cmd,
            true
        ));
        assert!(!is_comma_shortcut(
            PhysicalKey::Code(KeyCode::F10),
            &Key::Named(NamedKey::F10),
            ctrl,
            false
        ));
        // The typed character decides on other layouts (the comma sits on a
        // different key), and an unnamed key falls back to the key position.
        assert!(is_comma_shortcut(
            PhysicalKey::Code(KeyCode::KeyM),
            &typed,
            ctrl,
            false
        ));
        assert!(!is_comma_shortcut(
            comma_key,
            &Key::Character(";".into()),
            ctrl,
            false
        ));
        assert!(is_comma_shortcut(
            comma_key,
            &Key::Unidentified(winit::keyboard::NativeKey::Unidentified),
            ctrl,
            false
        ));
    }

    #[test]
    fn the_shortcut_opens_and_closes_the_overlay_and_is_spelled_out_for_the_platform() {
        use winit::keyboard::{Key, KeyCode, ModifiersState, PhysicalKey};
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-shortcut");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());
        let macos = cfg!(target_os = "macos");
        let held = if macos {
            ModifiersState::SUPER
        } else {
            ModifiersState::CONTROL
        };
        let pressed = |modifiers| {
            is_comma_shortcut(
                PhysicalKey::Code(KeyCode::Comma),
                &Key::Character(",".into()),
                modifiers,
                macos,
            )
        };
        // The same press opens a closed overlay and closes an open one, the way
        // the window handler applies it.
        for expect_visible in [true, false, true, false] {
            assert!(pressed(held));
            if ui.visible() {
                ui.handle_key(KeyAction::Close, &store);
            } else {
                ui.open();
            }
            assert_eq!(ui.visible(), expect_visible);
        }
        assert!(!pressed(ModifiersState::empty()));
        assert_eq!(
            SHORTCUT_LABEL,
            if macos { "Cmd+, / F10" } else { "Ctrl+, / F10" }
        );
    }

    #[test]
    fn skip_startup_logos_is_a_controls_row_that_saves_and_keeps_the_preset() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-skip-splash");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::enhanced(), RenderSettings::enhanced());
        ui.open();
        assert_eq!(SettingRow::SkipSplash.label(), "Skip Startup Logos");
        assert_eq!(SettingRow::SkipSplash.tab(), SettingsTab::Controls);
        assert!(
            SettingsTab::Controls
                .rows()
                .contains(&SettingRow::SkipSplash)
        );
        assert_eq!(SettingRow::SkipSplash.display_value(&ui.settings), "Off");

        // Click its right stepper on the Controls & Sim tab.
        ui.set_tab(SettingsTab::Controls);
        let row = SettingRow::SkipSplash.tab_index();
        ui.pointer(Some(center(EngineSettingsUi::row_right_arrow_bounds(row))));
        ui.mouse_left(true, &store);
        let apply = ui.mouse_left(false, &store);
        assert!(ui.settings.skip_splash);
        assert_eq!(SettingRow::SkipSplash.display_value(&ui.settings), "On");
        assert_eq!(
            ui.settings.preset,
            Preset::Enhanced,
            "not a graphics choice"
        );
        assert!(apply.needs_next_launch, "it applies from the next launch");
        assert!(!apply.has_live_change());
        assert!(storage::load(&scratch.0, &path).unwrap().skip_splash);

        // Resetting the graphics preset keeps the start-up choice, and it can
        // be turned back off.
        ui.reset_to_original(&store);
        assert!(ui.settings.skip_splash);
        ui.cycle_row(SettingRow::SkipSplash, -1, &store);
        assert!(!ui.settings.skip_splash);
        assert!(!storage::load(&scratch.0, &path).unwrap().skip_splash);
    }

    #[test]
    fn controls_rows_and_tip_strip_fit_above_the_action_buttons() {
        let rows = SettingsTab::Controls.rows().len();
        let last = EngineSettingsUi::row_bounds(rows - 1);
        let tip_top = 328.;
        assert!(
            last[3] < tip_top,
            "last Controls row overlaps the tip strip"
        );
        const {
            assert!(358. < RESET_ORIGINAL_BUTTON[1]);
        }
    }

    #[test]
    fn all_display_controls_and_audio_rows_apply_live_except_skip_splash() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-all-live");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());
        ui.open();

        for row in SettingRow::ALL {
            match row {
                SettingRow::Preset => assert_eq!(row.timing(), ApplyTiming::Preset),
                SettingRow::SkipSplash => assert_eq!(row.timing(), ApplyTiming::NextLaunch),
                _ => assert_eq!(row.timing(), ApplyTiming::Live, "{row:?} should be Live"),
            }
        }

        // Window size, frame layout, MSAA, anisotropy, present filter, UI filter,
        // draw distance, and texture overrides all emit live-apply payloads.
        let win_size = ui.cycle_row(SettingRow::WindowSize, 1, &store);
        assert!(win_size.window_size.is_some());
        assert!(win_size.has_live_change());
        assert!(!win_size.needs_next_launch);

        let msaa = ui.cycle_row(SettingRow::Msaa, 1, &store);
        assert_eq!(msaa.msaa, Some(2));
        assert!(msaa.has_live_change());
        assert!(!msaa.needs_next_launch);

        let filter = ui.cycle_row(SettingRow::PresentFilter, 1, &store);
        assert!(filter.present_filter.is_some());
        assert!(filter.has_live_change());

        let aniso = ui.cycle_row(SettingRow::Anisotropy, 1, &store);
        assert_eq!(aniso.anisotropy, Some(2));
        assert!(aniso.has_live_change());

        let ui_filter = ui.cycle_row(SettingRow::UiFilter, 1, &store);
        assert!(ui_filter.ui_filter.is_some());
        assert!(ui_filter.has_live_change());

        let dist = ui.cycle_row(SettingRow::DrawDistance, 1, &store);
        assert!(dist.draw_distance_scale.is_some());
        assert!(dist.has_live_change());

        let overrides = ui.cycle_row(SettingRow::TextureOverrides, 1, &store);
        assert_eq!(overrides.texture_overrides, Some(true));
        assert!(overrides.has_live_change());

        // Switching presets live emits every graphics field and never requests restart.
        let enhanced = ui.apply_enhanced_preset(&store);
        assert_eq!(enhanced.frame_layout, Some(FrameLayout::Widescreen));
        assert_eq!(enhanced.msaa, Some(4));
        assert_eq!(enhanced.anisotropy, Some(16));
        assert_eq!(enhanced.present_filter, Some(PresentFilter::SharpBilinear));
        assert_eq!(enhanced.ui_filter, Some(UiFilter::Mmpx2x));
        assert_eq!(enhanced.texture_overrides, Some(false));
        assert!(!enhanced.needs_next_launch);
        assert!(!ui.needs_next_launch());

        // Resetting back to Original also emits every Original value live.
        let original = ui.reset_to_original(&store);
        assert_eq!(original.frame_layout, Some(FrameLayout::Stretch));
        assert_eq!(original.msaa, Some(1));
        assert_eq!(original.anisotropy, Some(1));
        assert_eq!(original.present_filter, Some(PresentFilter::Linear));
        assert_eq!(original.ui_filter, Some(UiFilter::Original));
        assert_eq!(original.texture_overrides, Some(false));
        assert!(!original.needs_next_launch);
    }

    #[test]
    fn controller_tab_persists_live_settings_and_preserves_graphics_preset() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-controller-tab");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::enhanced(), RenderSettings::enhanced());
        ui.open();

        // All 4 tabs stay within the panel bounds without overlap.
        let tabs = SettingsTab::ALL;
        for pair in tabs.windows(2) {
            assert!(
                pair[0].bounds()[2] < pair[1].bounds()[0],
                "{:?} overlaps {:?}",
                pair[0],
                pair[1]
            );
        }
        assert!(tabs[0].bounds()[0] >= PANEL_BOUNDS[0]);
        assert!(tabs[3].bounds()[2] <= PANEL_BOUNDS[2]);

        // Controller rows sit cleanly above the Controls Reference Card (y = 212..381).
        let last_ctrl_row = EngineSettingsUi::row_bounds(SettingsTab::Controller.rows().len() - 1);
        assert!(last_ctrl_row[3] < 212.0);

        ui.set_tab(SettingsTab::Controller);
        let hints = ui.cycle_row(SettingRow::ControllerHints, 1, &store);
        assert_eq!(hints.controller_hints, Some(ControllerHintsMode::Brief));
        assert!(hints.controller_changed());
        assert_eq!(ui.settings.preset, Preset::Enhanced);

        let cur = ui.cycle_row(SettingRow::ControllerCursorSpeed, 1, &store);
        assert_eq!(cur.controller_cursor_speed, Some(125));
        // Stepping up reaches 300%.
        for _ in 0..7 {
            ui.cycle_row(SettingRow::ControllerCursorSpeed, 1, &store);
        }
        assert_eq!(ui.settings.controller_cursor_speed, 300);
        let cam = ui.cycle_row(SettingRow::ControllerCameraSpeed, -1, &store);
        assert_eq!(cam.controller_camera_speed, Some(75));
        let mag = ui.cycle_row(SettingRow::ControllerMagnetism, 1, &store);
        assert_eq!(mag.controller_magnetism, Some(false));

        let reloaded = storage::load(&scratch.0, &path).unwrap();
        assert_eq!(reloaded.controller_hints, ControllerHintsMode::Brief);
        assert_eq!(reloaded.controller_cursor_speed, 300);
        assert_eq!(reloaded.controller_camera_speed, 75);
        assert!(!reloaded.controller_magnetism);

        // Resetting graphics preset preserves controller host preferences.
        ui.reset_to_original(&store);
        assert_eq!(ui.settings.controller_hints, ControllerHintsMode::Brief);
        assert_eq!(ui.settings.controller_cursor_speed, 300);
        assert_eq!(ui.settings.controller_camera_speed, 75);
        assert!(!ui.settings.controller_magnetism);
    }
}

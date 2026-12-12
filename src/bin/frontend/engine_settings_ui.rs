//! In-game Engine Settings overlay (`F10` anywhere in menus or live city).
//!
//! Renders with the engine's existing 2D UI `Surface` and font pipeline,
//! supports full keyboard (`Up`/`Down`/`Left`/`Right`/`Enter`/`Esc`/`F10`/`F3`)
//! and mouse navigation, saves changes immediately via `render_settings::storage`,
//! and emits structured `LiveApply` signals for live-reconfigurable settings.
use crate::{
    render_settings::{
        FrameLayout, PostAa, PresentFilter, Preset, RenderScale, RenderSettings, UiFilter,
        WindowMode, storage,
    },
    settings_menu::{Assets as SettingsAssets, OverlayFonts},
    ui::Surface,
};
use openmt2001::render::{PreparedScene, Renderer};

/// Logical 640x480 bounds of the main settings card.
pub const PANEL_BOUNDS: [f32; 4] = [28., 12., 612., 464.];
const ROW_LEFT: f32 = 40.;
const ROW_RIGHT: f32 = 600.;
const ROW_START_Y: f32 = 50.;
const ROW_HEIGHT: f32 = 19.;
const ROW_PITCH: f32 = 21.;
const LEFT_ARROW_BOUNDS_X: [f32; 2] = [280., 302.];
const VALUE_BOUNDS_X: [f32; 2] = [304., 458.];
const RIGHT_ARROW_BOUNDS_X: [f32; 2] = [460., 482.];
const TAG_BOUNDS_X: [f32; 2] = [486., 596.];

pub const RESET_ORIGINAL_BUTTON: [f32; 4] = [40., 390., 208., 414.];
pub const PRESET_ENHANCED_BUTTON: [f32; 4] = [220., 390., 388., 414.];
pub const CLOSE_BUTTON: [f32; 4] = [432., 390., 600., 414.];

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
    NextScene,
    Restart,
}

/// Every configurable row in the Engine Settings overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingRow {
    Preset,
    WindowMode,
    WindowSize,
    FrameLayout,
    RenderScale,
    Msaa,
    PostAa,
    Anisotropy,
    PresentFilter,
    UiFilter,
    DrawDistance,
    Fog,
    TextureOverrides,
    FpsOverlay,
    TurboSpeed,
    ModernCamera,
}

impl SettingRow {
    pub const ALL: [Self; 16] = [
        Self::Preset,
        Self::WindowMode,
        Self::WindowSize,
        Self::FrameLayout,
        Self::RenderScale,
        Self::Msaa,
        Self::PostAa,
        Self::Anisotropy,
        Self::PresentFilter,
        Self::UiFilter,
        Self::DrawDistance,
        Self::Fog,
        Self::TextureOverrides,
        Self::FpsOverlay,
        Self::TurboSpeed,
        Self::ModernCamera,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&row| row == self).unwrap()
    }

    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Preset => "Preset",
            Self::WindowMode => "Window Mode",
            Self::WindowSize => "Window Size",
            Self::FrameLayout => "Frame Layout",
            Self::RenderScale => "Render Scale",
            Self::Msaa => "MSAA",
            Self::PostAa => "Post AA",
            Self::Anisotropy => "Anisotropy",
            Self::PresentFilter => "Present Filter",
            Self::UiFilter => "UI Filter",
            Self::DrawDistance => "Draw Distance Scale",
            Self::Fog => "Fog",
            Self::TextureOverrides => "Texture Overrides",
            Self::FpsOverlay => "FPS Overlay (F3)",
            Self::TurboSpeed => "Turbo Speed (8x/16x)",
            Self::ModernCamera => "Modern Camera (WASD/Mouse)",
        }
    }

    pub fn timing(self) -> ApplyTiming {
        match self {
            Self::Preset => ApplyTiming::Preset,
            Self::WindowMode
            | Self::RenderScale
            | Self::PostAa
            | Self::Fog
            | Self::FpsOverlay
            | Self::TurboSpeed
            | Self::ModernCamera => ApplyTiming::Live,
            Self::Anisotropy | Self::UiFilter | Self::DrawDistance => ApplyTiming::NextScene,
            Self::WindowSize
            | Self::FrameLayout
            | Self::Msaa
            | Self::PresentFilter
            | Self::TextureOverrides => ApplyTiming::Restart,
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
            Self::DrawDistance => format_scale_factor(settings.draw_distance_scale),
            Self::Fog => bool_on_off(settings.fog).into(),
            Self::TextureOverrides => bool_on_off(settings.texture_overrides).into(),
            Self::FpsOverlay => bool_on_off(settings.show_fps_overlay).into(),
            Self::TurboSpeed => bool_on_off(settings.turbo_speed).into(),
            Self::ModernCamera => bool_on_off(settings.modern_camera).into(),
        }
    }

    pub fn differs_from_startup(self, current: &RenderSettings, startup: &RenderSettings) -> bool {
        match self {
            Self::Preset => current.preset != startup.preset,
            Self::WindowMode => current.window_mode != startup.window_mode,
            Self::WindowSize => current.window_size != startup.window_size,
            Self::FrameLayout => current.frame_layout != startup.frame_layout,
            Self::RenderScale => current.render_scale != startup.render_scale,
            Self::Msaa => current.msaa != startup.msaa,
            Self::PostAa => current.post_aa != startup.post_aa,
            Self::Anisotropy => current.anisotropy != startup.anisotropy,
            Self::PresentFilter => current.present_filter != startup.present_filter,
            Self::UiFilter => current.ui_filter != startup.ui_filter,
            Self::DrawDistance => {
                (current.draw_distance_scale - startup.draw_distance_scale).abs() > 1e-4
            }
            Self::Fog => current.fog != startup.fog,
            Self::TextureOverrides => current.texture_overrides != startup.texture_overrides,
            Self::FpsOverlay => current.show_fps_overlay != startup.show_fps_overlay,
            Self::TurboSpeed => current.turbo_speed != startup.turbo_speed,
            Self::ModernCamera => current.modern_camera != startup.modern_camera,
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
    Close,
}

/// Structured live-reconfiguration signal emitted after any setting edit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveApply {
    pub window_mode: Option<WindowMode>,
    pub render_scale: Option<RenderScale>,
    pub post_aa: Option<PostAa>,
    pub anisotropy: Option<u8>,
    pub ui_filter: Option<UiFilter>,
    pub draw_distance_scale: Option<f32>,
    pub fog: Option<bool>,
    pub show_fps_overlay: Option<bool>,
    pub turbo_speed: Option<bool>,
    pub modern_camera: Option<bool>,
    pub needs_restart: bool,
    pub needs_next_scene: bool,
}

impl LiveApply {
    pub fn has_live_change(&self) -> bool {
        self.window_mode.is_some()
            || self.render_scale.is_some()
            || self.post_aa.is_some()
            || self.anisotropy.is_some()
            || self.ui_filter.is_some()
            || self.draw_distance_scale.is_some()
            || self.fog.is_some()
            || self.show_fps_overlay.is_some()
            || self.turbo_speed.is_some()
            || self.modern_camera.is_some()
    }
}

#[derive(Clone, PartialEq)]
struct RenderKey {
    settings: RenderSettings,
    selected: usize,
    hovered: Option<Control>,
    pressed: Option<Control>,
    save_error: Option<String>,
    saved_notice: bool,
    needs_restart: bool,
    needs_next_scene: bool,
}

/// Stateful controller and surface builder for the `F10` Engine Settings overlay.
pub struct EngineSettingsUi {
    pub settings: RenderSettings,
    startup: RenderSettings,
    visible: bool,
    pub selected: usize,
    pointer: Option<[f32; 2]>,
    hovered: Option<Control>,
    pressed: Option<Control>,
    right_pressed: Option<usize>,
    dirty: bool,
    pub save_error: Option<String>,
    saved_notice: bool,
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
            selected: 0,
            pointer: None,
            hovered: None,
            pressed: None,
            right_pressed: None,
            dirty: false,
            save_error: None,
            saved_notice: false,
            prepared: None,
        }
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn hovering_interactive(&self) -> bool {
        self.hovered.is_some()
    }

    pub fn open(&mut self) {
        self.visible = true;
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
        let count = SettingRow::ALL.len() as i32;
        self.selected = (self.selected as i32 + delta).rem_euclid(count) as usize;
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

    /// Reset all render settings to `Preset::Original` (preserving window & FPS HUD
    /// preferences), save immediately, and return live-apply signals.
    pub fn reset_to_original(&mut self, store: &storage::Store) -> LiveApply {
        let before = self.settings.clone();
        let preserved = (
            self.settings.window_size,
            self.settings.window_mode,
            self.settings.show_fps_overlay,
        );
        self.settings = RenderSettings::original();
        (
            self.settings.window_size,
            self.settings.window_mode,
            self.settings.show_fps_overlay,
        ) = preserved;
        self.commit_change(&before, store, true)
    }

    /// Apply `Preset::Enhanced` (preserving window & FPS HUD preferences), save
    /// immediately, and return live-apply signals.
    pub fn apply_enhanced_preset(&mut self, store: &storage::Store) -> LiveApply {
        let before = self.settings.clone();
        let preserved = (
            self.settings.window_size,
            self.settings.window_mode,
            self.settings.show_fps_overlay,
        );
        self.settings = RenderSettings::enhanced();
        (
            self.settings.window_size,
            self.settings.window_mode,
            self.settings.show_fps_overlay,
        ) = preserved;
        self.commit_change(&before, store, true)
    }

    /// Cycle the currently selected row by `direction` (`-1` or `+1`), save immediately,
    /// and return any live-apply signal.
    pub fn cycle_selected(&mut self, direction: i32, store: &storage::Store) -> LiveApply {
        let Some(row) = SettingRow::from_index(self.selected) else {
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
                let preserved = (s.window_size, s.window_mode, s.show_fps_overlay);
                *s = match cycle_slice(
                    s.preset,
                    &[Preset::Original, Preset::Enhanced, Preset::Custom],
                    direction,
                ) {
                    Preset::Original => RenderSettings::original(),
                    Preset::Enhanced => RenderSettings::enhanced(),
                    Preset::Custom => RenderSettings {
                        preset: Preset::Custom,
                        ..s.clone()
                    },
                };
                (s.window_size, s.window_mode, s.show_fps_overlay) = preserved;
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
        }
        self.commit_change(&before, store, preset_changed)
    }

    pub fn needs_restart(&self) -> bool {
        SettingRow::ALL.iter().any(|row| {
            row.timing() == ApplyTiming::Restart
                && row.differs_from_startup(&self.settings, &self.startup)
        })
    }

    pub fn needs_next_scene(&self) -> bool {
        SettingRow::ALL.iter().any(|row| {
            row.timing() == ApplyTiming::NextScene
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
        LiveApply {
            window_mode: (after.window_mode != before.window_mode).then_some(after.window_mode),
            render_scale: (preset_reset || after.render_scale != before.render_scale)
                .then_some(after.render_scale),
            post_aa: (preset_reset || after.post_aa != before.post_aa).then_some(after.post_aa),
            anisotropy: (preset_reset || after.anisotropy != before.anisotropy)
                .then_some(after.anisotropy),
            ui_filter: (preset_reset || after.ui_filter != before.ui_filter)
                .then_some(after.ui_filter),
            draw_distance_scale: (preset_reset
                || (after.draw_distance_scale - before.draw_distance_scale).abs() > 1e-4)
                .then_some(after.draw_distance_scale),
            fog: (preset_reset || after.fog != before.fog).then_some(after.fog),
            show_fps_overlay: (after.show_fps_overlay != before.show_fps_overlay)
                .then_some(after.show_fps_overlay),
            turbo_speed: (preset_reset || after.turbo_speed != before.turbo_speed)
                .then_some(after.turbo_speed),
            modern_camera: (preset_reset || after.modern_camera != before.modern_camera)
                .then_some(after.modern_camera),
            needs_restart: self.needs_restart(),
            needs_next_scene: self.needs_next_scene(),
        }
    }

    fn hit(&self) -> Option<Control> {
        let [x, y] = self.pointer?;
        if in_bounds([x, y], RESET_ORIGINAL_BUTTON) {
            return Some(Control::ResetOriginal);
        }
        if in_bounds([x, y], PRESET_ENHANCED_BUTTON) {
            return Some(Control::PresetEnhanced);
        }
        if in_bounds([x, y], CLOSE_BUTTON) {
            return Some(Control::Close);
        }
        for row in 0..SettingRow::ALL.len() {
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

    fn render_key(&self) -> RenderKey {
        RenderKey {
            settings: self.settings.clone(),
            selected: self.selected,
            hovered: self.hovered,
            pressed: self.pressed,
            save_error: self.save_error.clone(),
            saved_notice: self.saved_notice,
            needs_restart: self.needs_restart(),
            needs_next_scene: self.needs_next_scene(),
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
            [pl + 12., pt + 2., pl + 310., pt + 32.],
            0xffffffff,
        )?;
        draw_ascii_style9(
            &mut small,
            fonts.small_tab,
            "F10: Panel   |   F3: FPS HUD",
            [pr - 220., pt + 7., pr - 12., pt + 27.],
            0xffd4c2f5,
        )?;

        for (index, row) in SettingRow::ALL.iter().copied().enumerate() {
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

            let label_color = if selected { 0xff3afd87 } else { 0xff9be7c4 };
            draw_ascii_left(
                &mut body,
                fonts.body_tab,
                row.label(),
                [l + 8., t + 2., LEFT_ARROW_BOUNDS_X[0] - 6., b - 1.],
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

            let pending = row.differs_from_startup(&self.settings, &self.startup);
            let (tag_text, tag_color) = match row.timing() {
                ApplyTiming::Preset => {
                    if self.needs_restart() {
                        ("*Restart", 0xfffbbf24)
                    } else {
                        ("Preset", 0xffcbd5e1)
                    }
                }
                ApplyTiming::Live => ("Live", 0xff6ee7b7),
                ApplyTiming::NextScene => {
                    if pending {
                        ("+Next scene", 0xff38bdf8)
                    } else {
                        ("Next scene", 0xff7dd3fc)
                    }
                }
                ApplyTiming::Restart => {
                    if pending {
                        ("*Restart", 0xfffbbf24)
                    } else {
                        ("Restart", 0xfffcd34d)
                    }
                }
            };
            draw_ascii_style9(
                &mut small,
                fonts.small_tab,
                tag_text,
                [TAG_BOUNDS_X[0], t, TAG_BOUNDS_X[1], b],
                tag_color,
            )?;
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
            (
                format!("Save failed: {error} (retry on edit/close)"),
                0xffff7b72,
            )
        } else if self.needs_restart() {
            (
                "Saved to config. Restart required for (*) changes.".into(),
                0xfffbbf24,
            )
        } else if self.needs_next_scene() {
            (
                "Saved to config. (+) changes apply on next scene.".into(),
                0xff7dd3fc,
            )
        } else if self.saved_notice {
            (
                "Saved to config. Live changes applied immediately.".into(),
                0xff6ee7b7,
            )
        } else {
            (
                "Live settings apply now; (*) restart, (+) next scene.".into(),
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
        draw_ascii_style9(
            &mut small,
            fonts.small_tab,
            "Up/Down: Select   Left/Right/Enter/Click: Change   F3: FPS   Esc/F10: Close",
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
        let key = self.render_key();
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

fn in_bounds(point: [f32; 2], bounds: [f32; 4]) -> bool {
    point[0] >= bounds[0] && point[0] <= bounds[2] && point[1] >= bounds[1] && point[1] <= bounds[3]
}

fn draw_border(art: &mut Surface, bounds: [f32; 4], color: u32) {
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

fn button_color(base: u32, hovered: bool, pressed: bool) -> u32 {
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

fn draw_ascii_style9(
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
    fn keyboard_navigation_wraps_and_cycles_every_setting() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-nav");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());
        ui.open();
        assert!(ui.visible());
        assert_eq!(ui.selected, 0);

        // Wrapping upward from 0 lands on the last row (ModernCamera).
        ui.handle_key(KeyAction::Up, &store);
        assert_eq!(ui.selected, SettingRow::ALL.len() - 1);
        assert_eq!(SettingRow::ALL.len(), 16);
        assert_eq!(
            SettingRow::from_index(ui.selected),
            Some(SettingRow::ModernCamera)
        );
        // Wrapping downward returns to 0.
        ui.handle_key(KeyAction::Down, &store);
        assert_eq!(ui.selected, 0);

        // Verify exact cycle lengths for every non-preset row.
        for (row, expected_count) in [
            (SettingRow::WindowMode, 2),
            (SettingRow::WindowSize, WINDOW_SIZE_CHOICES.len()),
            (SettingRow::FrameLayout, FRAME_LAYOUT_CHOICES.len()),
            (SettingRow::RenderScale, RENDER_SCALE_CHOICES.len()),
            (SettingRow::Msaa, 4),
            (SettingRow::PostAa, 2),
            (SettingRow::Anisotropy, 5),
            (SettingRow::PresentFilter, 3),
            (SettingRow::UiFilter, 2),
            (SettingRow::DrawDistance, 4),
            (SettingRow::Fog, 2),
            (SettingRow::TextureOverrides, 2),
            (SettingRow::FpsOverlay, 2),
            (SettingRow::TurboSpeed, 2),
            (SettingRow::ModernCamera, 2),
        ] {
            ui.settings = RenderSettings::original();
            ui.selected = row.index();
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
    fn mouse_clicks_steppers_buttons_and_close_immediately_save() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-mouse");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());
        ui.open();

        // Unchanged visit creates no file.
        ui.close(&store).unwrap();
        assert!(!path.exists());

        ui.open();
        // Click right stepper on FrameLayout (Stretch -> Pillarbox -> Aspect -> Widescreen -> Integer).
        let fl_row = SettingRow::FrameLayout.index();
        ui.pointer(Some(center(EngineSettingsUi::row_right_arrow_bounds(
            fl_row,
        ))));
        ui.mouse_left(true, &store);
        assert_eq!(ui.settings.frame_layout, FrameLayout::Stretch);
        let apply = ui.mouse_left(false, &store);
        assert_eq!(ui.settings.frame_layout, FrameLayout::Pillarbox);
        assert!(apply.needs_restart);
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

        // Click Enhanced preset button.
        ui.pointer(Some(center(PRESET_ENHANCED_BUTTON)));
        ui.mouse_left(true, &store);
        let enhanced_apply = ui.mouse_left(false, &store);
        assert_eq!(ui.settings, RenderSettings::enhanced());
        assert_eq!(enhanced_apply.anisotropy, Some(16));
        assert_eq!(enhanced_apply.ui_filter, Some(UiFilter::Mmpx2x));
        assert!(enhanced_apply.needs_restart);
        assert!(enhanced_apply.needs_next_scene);

        // Click Reset: Original button.
        ui.pointer(Some(center(RESET_ORIGINAL_BUTTON)));
        ui.mouse_left(true, &store);
        let reset_apply = ui.mouse_left(false, &store);
        assert_eq!(ui.settings, RenderSettings::original());
        assert!(!reset_apply.needs_restart);
        assert!(!reset_apply.needs_next_scene);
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
    fn live_apply_signals_and_fps_overlay_persistence_round_trip() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-ui-live");
        let path = scratch.0.join("config.json");
        let store = shared_store(&path);
        let mut ui = EngineSettingsUi::new(RenderSettings::original(), RenderSettings::original());

        // Global F3 toggle works even while overlay is closed and persists immediately.
        assert!(!ui.visible());
        let apply = ui.toggle_fps_overlay(&store);
        assert_eq!(apply.show_fps_overlay, Some(true));
        assert!(!apply.needs_restart);
        assert!(ui.settings.show_fps_overlay);
        assert_eq!(ui.settings.preset, Preset::Original);
        let reloaded = storage::load(&scratch.0, &path).unwrap();
        assert!(reloaded.show_fps_overlay);
        assert_eq!(reloaded.preset, Preset::Original);

        // Window mode emits live window_mode signal without changing render preset.
        ui.open();
        let wm = ui.cycle_row(SettingRow::WindowMode, 1, &store);
        assert_eq!(wm.window_mode, Some(WindowMode::Borderless));
        assert_eq!(ui.settings.preset, Preset::Original);
        assert!(!wm.needs_restart);

        // Render scale emits live render_scale signal.
        let rs = ui.cycle_row(SettingRow::RenderScale, 1, &store);
        assert_eq!(rs.render_scale, Some(RenderScale::Fixed));
        assert_eq!(ui.settings.preset, Preset::Custom);

        // Post AA emits live post_aa signal.
        let aa = ui.cycle_row(SettingRow::PostAa, 1, &store);
        assert_eq!(aa.post_aa, Some(PostAa::Fxaa));

        // Fog emits live fog signal.
        let fog = ui.cycle_row(SettingRow::Fog, 1, &store);
        assert_eq!(fog.fog, Some(false));

        // Draw distance emits live/next-scene draw_distance_scale signal.
        let dd = ui.cycle_row(SettingRow::DrawDistance, 1, &store);
        assert_eq!(dd.draw_distance_scale, Some(1.25));
        assert!(dd.needs_next_scene);

        // Resetting to Original resets render fields while keeping window_mode + show_fps_overlay.
        let reset = ui.reset_to_original(&store);
        assert_eq!(ui.settings.preset, Preset::Original);
        assert_eq!(ui.settings.render_scale, RenderScale::Native);
        assert_eq!(ui.settings.post_aa, PostAa::Off);
        assert!(ui.settings.fog);
        assert_eq!(ui.settings.draw_distance_scale, 1.0);
        assert_eq!(ui.settings.window_mode, WindowMode::Borderless);
        assert!(ui.settings.show_fps_overlay);
        assert_eq!(reset.post_aa, Some(PostAa::Off));
        assert_eq!(reset.fog, Some(true));
        assert_eq!(reset.render_scale, Some(RenderScale::Native));
        assert_eq!(reset.draw_distance_scale, Some(1.0));
        assert_eq!(storage::load(&scratch.0, &path).unwrap(), ui.settings);
    }

    #[test]
    fn build_surfaces_fits_within_logical_canvas_with_no_overlap() {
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
        let surfaces = ui.build_surfaces(&fonts).unwrap();
        assert!(!surfaces.is_empty());
        assert!(!surfaces[0].vertices.is_empty());
        assert!(surfaces[1..].iter().any(|s| !s.vertices.is_empty()));
        // Header stays cleanly above row 0, rows never overlap, and last row stays above buttons.
        let first_row = EngineSettingsUi::row_bounds(0);
        assert!(PANEL_BOUNDS[1] + 34. < first_row[1]);
        for index in 1..SettingRow::ALL.len() {
            let prev = EngineSettingsUi::row_bounds(index - 1);
            let curr = EngineSettingsUi::row_bounds(index);
            assert!(prev[3] < curr[1], "row {index} overlaps previous row");
        }
        let last_row = EngineSettingsUi::row_bounds(SettingRow::ALL.len() - 1);
        assert!(last_row[3] < RESET_ORIGINAL_BUTTON[1]);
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

        // Toggle Turbo Speed via mouse click on the F10 row right stepper.
        let turbo_row = SettingRow::TurboSpeed.index();
        ui.pointer(Some(center(EngineSettingsUi::row_right_arrow_bounds(
            turbo_row,
        ))));
        ui.mouse_left(true, &store);
        let turbo_on = ui.mouse_left(false, &store);
        assert!(ui.settings.turbo_speed);
        assert_eq!(SettingRow::TurboSpeed.display_value(&ui.settings), "On");
        assert_eq!(turbo_on.turbo_speed, Some(true));
        assert!(turbo_on.has_live_change());
        assert!(!turbo_on.needs_restart);
        assert!(!turbo_on.needs_next_scene);
        assert!(storage::load(&scratch.0, &path).unwrap().turbo_speed);

        // Toggle Modern Camera via keyboard confirmation in F10.
        ui.selected = SettingRow::ModernCamera.index();
        let cam_on = ui.handle_key(KeyAction::Confirm, &store);
        assert!(ui.settings.modern_camera);
        assert_eq!(SettingRow::ModernCamera.display_value(&ui.settings), "On");
        assert_eq!(cam_on.modern_camera, Some(true));
        assert!(cam_on.has_live_change());
        assert!(!cam_on.needs_restart);
        assert!(!cam_on.needs_next_scene);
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

        let msaa_row = SettingRow::Msaa.index();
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
        ui.selected = SettingRow::FrameLayout.index();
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
            assert!(apply.needs_restart);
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
}

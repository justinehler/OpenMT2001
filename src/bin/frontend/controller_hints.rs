//! Native-styled context-aware controller button hint bar and shared badge renderer.
//!
//! Draws a sleek, translucent bottom-edge hint strip matching Monopoly Tycoon's
//! and Engine Settings' navy/border/bitmap-font aesthetic whenever controller mode
//! is active (`Auto` mode) or pinned (`Always`). Completely non-interactive and
//! emits zero GPU draws when hidden so `Preset::Original` output stays identical.
use crate::{
    engine_settings_ui::{draw_ascii_style9, draw_border},
    frame_target::FrameTarget,
    render_settings::ControllerHintsMode,
    settings_menu::{Assets as SettingsAssets, OverlayFonts},
    ui::Surface,
};
use openmt2001::render::{PreparedScene, Renderer};
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// Auto-hide duration when a context is shown for the first time (`FirstUse`).
pub const FIRST_USE_DURATION: Duration = Duration::from_secs(10);
/// Auto-hide duration in `Brief` mode when waking the controller or switching contexts.
pub const BRIEF_DURATION: Duration = Duration::from_secs(8);
/// Auto-hide duration for an on-demand `R3` hint peek.
pub const PEEK_DURATION: Duration = Duration::from_secs(10);

/// Standard bottom-edge bar bounds (`640x480` logical UI canvas),
/// 1px clear below `EngineSettingsButton::HINT_BOUNDS` (`y = 443..457`).
pub const BAR_BOUNDS: [f32; 4] = [18., 458., 622., 477.];
/// Raised bar bounds when the original `GAME PAUSED` band occupies `y = 450..480`.
pub const PAUSED_BAR_BOUNDS: [f32; 4] = [18., 426., 622., 446.];

/// Color theme for a native-styled controller button badge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeTone {
    /// Xbox A (Emerald Green)
    Green,
    /// Xbox B (Crimson Red)
    Red,
    /// Xbox X (Cobalt Blue)
    Blue,
    /// Xbox Y (Gold / Amber)
    Yellow,
    /// Shoulders, Triggers, Sticks, D-Pad, Start/View (Steel Navy)
    Neutral,
}

impl BadgeTone {
    pub fn colors(self) -> (u32, u32, u32) {
        // (fill, border, text)
        match self {
            Self::Green => (0xff1d7a46, 0xff4be68c, 0xffffffff),
            Self::Red => (0xff9c2930, 0xffff7880, 0xffffffff),
            Self::Blue => (0xff1f5aa6, 0xff6eb4ff, 0xffffffff),
            Self::Yellow => (0xff9b6b12, 0xffffd85c, 0xffffffff),
            Self::Neutral => (0xff263750, 0xff7090b8, 0xfff0f6fc),
        }
    }
}

/// One badge + action label item in a hint bar or controls reference card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HintItem {
    pub badge: &'static str,
    pub tone: BadgeTone,
    pub label: &'static str,
}

/// Active screen context that chooses which concise controller hints appear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HintContext {
    SplashOrIntro,
    MainMenu,
    CityView {
        paused: bool,
    },
    StrategicMap {
        paused: bool,
    },
    BuildPlanner {
        grid_step: bool,
        can_confirm: bool,
        paused: bool,
    },
    Auction,
    BusinessAdjustment {
        paused: bool,
    },
    Dialog {
        paused: bool,
    },
}

impl HintContext {
    /// Stable bitmask flag identifying this high-level screen context for
    /// `FirstUse` persistence (`controller_hints_seen`) and `Brief` tracking.
    pub const fn seen_bit(self) -> u8 {
        match self {
            Self::MainMenu => 1 << 0,
            Self::CityView { .. } => 1 << 1,
            Self::StrategicMap { .. } => 1 << 2,
            Self::BuildPlanner { .. } => 1 << 3,
            Self::Auction => 1 << 4,
            Self::BusinessAdjustment { .. } => 1 << 5,
            Self::Dialog { .. } => 1 << 6,
            Self::SplashOrIntro => 1 << 7,
        }
    }

    pub fn is_paused(self) -> bool {
        match self {
            Self::CityView { paused, .. }
            | Self::StrategicMap { paused }
            | Self::BuildPlanner { paused, .. }
            | Self::BusinessAdjustment { paused }
            | Self::Dialog { paused } => paused,
            Self::SplashOrIntro | Self::MainMenu | Self::Auction => false,
        }
    }

    pub fn items(self) -> &'static [HintItem] {
        const SPLASH: &[HintItem] = &[HintItem {
            badge: "A",
            tone: BadgeTone::Green,
            label: "Skip",
        }];
        const MENU: &[HintItem] = &[
            HintItem {
                badge: "LS",
                tone: BadgeTone::Neutral,
                label: "Cursor",
            },
            HintItem {
                badge: "A",
                tone: BadgeTone::Green,
                label: "Select",
            },
            HintItem {
                badge: "B",
                tone: BadgeTone::Red,
                label: "Back",
            },
            HintItem {
                badge: "View",
                tone: BadgeTone::Neutral,
                label: "Settings",
            },
        ];
        const CITY_PLAY: &[HintItem] = &[
            HintItem {
                badge: "A",
                tone: BadgeTone::Green,
                label: "Select",
            },
            HintItem {
                badge: "B",
                tone: BadgeTone::Red,
                label: "Back",
            },
            HintItem {
                badge: "X",
                tone: BadgeTone::Blue,
                label: "Pause",
            },
            HintItem {
                badge: "Y",
                tone: BadgeTone::Yellow,
                label: "Map",
            },
            HintItem {
                badge: "RS",
                tone: BadgeTone::Neutral,
                label: "Pan",
            },
            HintItem {
                badge: "LB/RB",
                tone: BadgeTone::Neutral,
                label: "Orbit",
            },
            HintItem {
                badge: "LT/RT",
                tone: BadgeTone::Neutral,
                label: "Zoom",
            },
            HintItem {
                badge: "View",
                tone: BadgeTone::Neutral,
                label: "Settings",
            },
        ];
        const CITY_PAUSED: &[HintItem] = &[
            HintItem {
                badge: "A",
                tone: BadgeTone::Green,
                label: "Select",
            },
            HintItem {
                badge: "B",
                tone: BadgeTone::Red,
                label: "Back",
            },
            HintItem {
                badge: "X",
                tone: BadgeTone::Blue,
                label: "Resume",
            },
            HintItem {
                badge: "Y",
                tone: BadgeTone::Yellow,
                label: "Map",
            },
            HintItem {
                badge: "RS",
                tone: BadgeTone::Neutral,
                label: "Pan",
            },
            HintItem {
                badge: "LT/RT",
                tone: BadgeTone::Neutral,
                label: "Zoom",
            },
            HintItem {
                badge: "View",
                tone: BadgeTone::Neutral,
                label: "Settings",
            },
        ];
        const STRATEGIC_PLAY: &[HintItem] = &[
            HintItem {
                badge: "LS",
                tone: BadgeTone::Neutral,
                label: "Cursor",
            },
            HintItem {
                badge: "A",
                tone: BadgeTone::Green,
                label: "Focus Block",
            },
            HintItem {
                badge: "Y",
                tone: BadgeTone::Yellow,
                label: "City View",
            },
            HintItem {
                badge: "X",
                tone: BadgeTone::Blue,
                label: "Pause",
            },
            HintItem {
                badge: "D-Pad",
                tone: BadgeTone::Neutral,
                label: "Speed",
            },
            HintItem {
                badge: "View",
                tone: BadgeTone::Neutral,
                label: "Settings",
            },
        ];
        const STRATEGIC_PAUSED: &[HintItem] = &[
            HintItem {
                badge: "LS",
                tone: BadgeTone::Neutral,
                label: "Cursor",
            },
            HintItem {
                badge: "A",
                tone: BadgeTone::Green,
                label: "Focus Block",
            },
            HintItem {
                badge: "Y",
                tone: BadgeTone::Yellow,
                label: "City View",
            },
            HintItem {
                badge: "X",
                tone: BadgeTone::Blue,
                label: "Resume",
            },
            HintItem {
                badge: "View",
                tone: BadgeTone::Neutral,
                label: "Settings",
            },
        ];
        const BUILD_GRID: &[HintItem] = &[
            HintItem {
                badge: "D-Pad",
                tone: BadgeTone::Neutral,
                label: "Snap Lot",
            },
            HintItem {
                badge: "Hold A",
                tone: BadgeTone::Green,
                label: "Drag Footprint",
            },
            HintItem {
                badge: "B",
                tone: BadgeTone::Red,
                label: "Back",
            },
            HintItem {
                badge: "LB/RB",
                tone: BadgeTone::Neutral,
                label: "Orbit",
            },
            HintItem {
                badge: "LT/RT",
                tone: BadgeTone::Neutral,
                label: "Zoom",
            },
        ];
        const BUILD_GRID_CONFIRM: &[HintItem] = &[
            HintItem {
                badge: "D-Pad",
                tone: BadgeTone::Neutral,
                label: "Snap Lot",
            },
            HintItem {
                badge: "Hold A",
                tone: BadgeTone::Green,
                label: "Drag Size",
            },
            HintItem {
                badge: "X",
                tone: BadgeTone::Blue,
                label: "Build",
            },
            HintItem {
                badge: "B",
                tone: BadgeTone::Red,
                label: "Back",
            },
        ];
        const BUILD_OTHER: &[HintItem] = &[
            HintItem {
                badge: "A",
                tone: BadgeTone::Green,
                label: "Select",
            },
            HintItem {
                badge: "LB/RB",
                tone: BadgeTone::Neutral,
                label: "Adjust",
            },
            HintItem {
                badge: "B",
                tone: BadgeTone::Red,
                label: "Cancel",
            },
        ];
        const BUILD_OTHER_CONFIRM: &[HintItem] = &[
            HintItem {
                badge: "A",
                tone: BadgeTone::Green,
                label: "Select",
            },
            HintItem {
                badge: "X",
                tone: BadgeTone::Blue,
                label: "Build",
            },
            HintItem {
                badge: "LB/RB",
                tone: BadgeTone::Neutral,
                label: "Adjust",
            },
            HintItem {
                badge: "B",
                tone: BadgeTone::Red,
                label: "Cancel",
            },
        ];
        const AUCTION: &[HintItem] = &[
            HintItem {
                badge: "A",
                tone: BadgeTone::Green,
                label: "Bid +",
            },
            HintItem {
                badge: "X",
                tone: BadgeTone::Blue,
                label: "Bid ++",
            },
            HintItem {
                badge: "Y",
                tone: BadgeTone::Yellow,
                label: "Bid +++",
            },
            HintItem {
                badge: "B",
                tone: BadgeTone::Red,
                label: "Pass",
            },
            HintItem {
                badge: "LS",
                tone: BadgeTone::Neutral,
                label: "Cursor",
            },
        ];
        const ADJUSTMENT: &[HintItem] = &[
            HintItem {
                badge: "LS",
                tone: BadgeTone::Neutral,
                label: "Cursor",
            },
            HintItem {
                badge: "A",
                tone: BadgeTone::Green,
                label: "Adjust",
            },
            HintItem {
                badge: "B",
                tone: BadgeTone::Red,
                label: "Close",
            },
        ];
        const DIALOG: &[HintItem] = &[
            HintItem {
                badge: "A",
                tone: BadgeTone::Green,
                label: "Confirm",
            },
            HintItem {
                badge: "B",
                tone: BadgeTone::Red,
                label: "Cancel",
            },
            HintItem {
                badge: "LS",
                tone: BadgeTone::Neutral,
                label: "Cursor",
            },
        ];

        match self {
            Self::SplashOrIntro => SPLASH,
            Self::MainMenu => MENU,
            Self::CityView { paused: true, .. } => CITY_PAUSED,
            Self::CityView { paused: false, .. } => CITY_PLAY,
            Self::StrategicMap { paused: true } => STRATEGIC_PAUSED,
            Self::StrategicMap { paused: false } => STRATEGIC_PLAY,
            Self::BuildPlanner {
                grid_step: true,
                can_confirm: true,
                ..
            } => BUILD_GRID_CONFIRM,
            Self::BuildPlanner {
                grid_step: true,
                can_confirm: false,
                ..
            } => BUILD_GRID,
            Self::BuildPlanner {
                grid_step: false,
                can_confirm: true,
                ..
            } => BUILD_OTHER_CONFIRM,
            Self::BuildPlanner {
                grid_step: false,
                can_confirm: false,
                ..
            } => BUILD_OTHER,
            Self::Auction => AUCTION,
            Self::BusinessAdjustment { .. } => ADJUSTMENT,
            Self::Dialog { .. } => DIALOG,
        }
    }
}

/// Draw a single colored button badge pill (`[A]`, `[LB/RB]`, etc.) into `art` and `small`.
pub fn draw_button_badge(
    art: &mut Surface,
    small: &mut [Surface],
    small_tab: &[u8],
    bounds: [f32; 4],
    badge: &str,
    tone: BadgeTone,
) -> Result<(), String> {
    let (fill, border, text_color) = tone.colors();
    art.rect(bounds, [fill; 4]);
    draw_border(art, bounds, border);
    draw_ascii_style9(small, small_tab, badge, bounds, text_color)
}

fn measure_text_width(text: &str) -> f32 {
    // Approximate advance for the small bitmap font (~5.6px/char), slightly padded.
    (text.len() as f32 * 5.7).max(8.0)
}

fn badge_width(badge: &str) -> f32 {
    (badge.len() as f32 * 6.0 + 9.0).max(16.0)
}

/// Build the 2D surfaces for the context-aware controller hint bar.
pub fn build_surfaces(
    fonts: &OverlayFonts<'_>,
    context: HintContext,
) -> Result<Vec<Surface>, String> {
    let items = context.items();
    let base = if context.is_paused() {
        PAUSED_BAR_BOUNDS
    } else {
        BAR_BOUNDS
    };
    let [min_l, top, max_r, bottom] = base;

    let item_gap = 10.0f32;
    let badge_label_gap = 4.0f32;
    let total_content: f32 = items
        .iter()
        .map(|it| badge_width(it.badge) + badge_label_gap + measure_text_width(it.label))
        .sum::<f32>()
        + item_gap * items.len().saturating_sub(1) as f32;
    let desired_width = (total_content + 18.0).min(max_r - min_l);
    let left = ((min_l + max_r - desired_width) * 0.5).max(min_l);
    let right = (left + desired_width).min(max_r);
    let bar = [left, top, right, bottom];

    let mut art = Surface::solid();
    art.rect(bar, [0xdc0d1424; 4]);
    draw_border(&mut art, bar, 0xd05a7599);
    // Subtle top highlight stripe matching Engine Settings styling.
    art.rect(
        [left + 1., top + 1., right - 1., top + 2.5],
        [0x60402870; 4],
    );

    let mut small = fonts.small.to_vec();
    let mut x = left + 9.0;
    let badge_top = top + 3.0;
    let badge_bottom = bottom - 3.0;

    for item in items {
        let bw = badge_width(item.badge);
        let lw = measure_text_width(item.label);
        if x + bw + badge_label_gap + lw > right - 5.0 {
            break;
        }
        draw_button_badge(
            &mut art,
            &mut small,
            fonts.small_tab,
            [x, badge_top, x + bw, badge_bottom],
            item.badge,
            item.tone,
        )?;
        x += bw + badge_label_gap;
        draw_ascii_style9(
            &mut small,
            fonts.small_tab,
            item.label,
            [x, top + 2.0, (x + lw + 2.0).min(right - 4.0), bottom - 2.0],
            0xfff0f6fc,
        )?;
        x += lw + item_gap;
    }

    let mut surfaces = vec![art];
    surfaces.extend(small);
    Ok(surfaces)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CacheKey {
    context: HintContext,
    settings_generation: u64,
}

/// Stateful controller hint visibility scheduler supporting `FirstUse`
/// (persisted once per context), `Brief` (per-session / context switch),
/// `Always`, `Off`, and on-demand `R3` peek/dismiss.
#[derive(Clone, Debug)]
pub struct HintTracker {
    seen_mask: u8,
    session_seen_mask: u8,
    active_bit: Option<u8>,
    active_until: Option<Instant>,
    peeking_until: Option<Instant>,
    always_hidden: bool,
}

impl Default for HintTracker {
    fn default() -> Self {
        Self::new(0)
    }
}

impl HintTracker {
    pub fn new(seen_mask: u8) -> Self {
        Self {
            seen_mask,
            session_seen_mask: 0,
            active_bit: None,
            active_until: None,
            peeking_until: None,
            always_hidden: false,
        }
    }

    pub fn seen_mask(&self) -> u8 {
        self.seen_mask
    }

    /// Reset transient timers when the user changes `Button Hints` in Engine Settings.
    pub fn on_mode_changed(&mut self) {
        self.session_seen_mask = 0;
        self.active_bit = None;
        self.active_until = None;
        self.peeking_until = None;
        self.always_hidden = false;
    }

    /// `R3` quick peek / dismiss without changing the user's saved hint preference.
    pub fn toggle_peek(
        &mut self,
        mode: ControllerHintsMode,
        controller_active: bool,
        context: HintContext,
        now: Instant,
    ) {
        let currently_visible = self.is_visible_now(mode, controller_active, context, now);
        match mode {
            ControllerHintsMode::Always => {
                self.always_hidden = currently_visible;
                self.peeking_until = None;
                self.active_until = None;
                self.active_bit = None;
            }
            ControllerHintsMode::FirstUse
            | ControllerHintsMode::Brief
            | ControllerHintsMode::Off => {
                if currently_visible {
                    self.peeking_until = None;
                    self.active_until = None;
                    self.active_bit = None;
                } else {
                    self.peeking_until = Some(now + PEEK_DURATION);
                }
            }
        }
    }

    fn is_visible_now(
        &self,
        mode: ControllerHintsMode,
        controller_active: bool,
        context: HintContext,
        now: Instant,
    ) -> bool {
        if self.peeking_until.is_some_and(|until| now < until) {
            return true;
        }
        match mode {
            ControllerHintsMode::Always => !self.always_hidden,
            ControllerHintsMode::Off => false,
            ControllerHintsMode::FirstUse | ControllerHintsMode::Brief => {
                controller_active
                    && self.active_bit == Some(context.seen_bit())
                    && self.active_until.is_some_and(|until| now < until)
            }
        }
    }

    /// Evaluate visibility for the current frame. Returns `(visible, new_seen_mask)`
    /// where `Some(mask)` indicates a newly shown `FirstUse` context that should be persisted.
    pub fn update(
        &mut self,
        mode: ControllerHintsMode,
        controller_active: bool,
        context: HintContext,
        now: Instant,
    ) -> (bool, Option<u8>) {
        if self.peeking_until.is_some_and(|until| now >= until) {
            self.peeking_until = None;
        }
        if self.active_until.is_some_and(|until| now >= until) {
            self.active_until = None;
            self.active_bit = None;
        }

        if !controller_active {
            self.session_seen_mask = 0;
            self.active_until = None;
            self.active_bit = None;
            let visible = self.peeking_until.is_some()
                || (mode == ControllerHintsMode::Always && !self.always_hidden);
            return (visible, None);
        }

        if self.peeking_until.is_some() {
            return (true, None);
        }

        let bit = context.seen_bit();
        match mode {
            ControllerHintsMode::Off => (false, None),
            ControllerHintsMode::Always => (!self.always_hidden, None),
            ControllerHintsMode::FirstUse => {
                if self.seen_mask & bit == 0 {
                    self.seen_mask |= bit;
                    self.active_bit = Some(bit);
                    self.active_until = Some(now + FIRST_USE_DURATION);
                    (true, Some(self.seen_mask))
                } else if self.active_bit == Some(bit) && self.active_until.is_some() {
                    (true, None)
                } else {
                    self.active_bit = None;
                    self.active_until = None;
                    (false, None)
                }
            }
            ControllerHintsMode::Brief => {
                if self.session_seen_mask & bit == 0 {
                    self.session_seen_mask |= bit;
                    self.active_bit = Some(bit);
                    self.active_until = Some(now + BRIEF_DURATION);
                    (true, None)
                } else if self.active_bit == Some(bit) && self.active_until.is_some() {
                    (true, None)
                } else {
                    self.active_bit = None;
                    self.active_until = None;
                    (false, None)
                }
            }
        }
    }
}

/// Cached GPU renderer for the context-aware controller hint bar.
#[derive(Default)]
pub struct ControllerHintsOverlay {
    cached: RefCell<Option<(CacheKey, PreparedScene)>>,
}

impl ControllerHintsOverlay {
    pub fn draw(
        &self,
        visible: bool,
        context: HintContext,
        assets: &SettingsAssets,
        renderer: &Renderer,
        target: &FrameTarget,
    ) -> Result<(), String> {
        let mut cached = self.cached.borrow_mut();
        if !visible {
            *cached = None;
            return Ok(());
        }
        let key = CacheKey {
            context,
            settings_generation: renderer.settings_generation(),
        };
        let needs_rebuild = cached.as_ref().is_none_or(|(k, _)| *k != key);
        if needs_rebuild {
            let fonts = assets.overlay_fonts();
            let surfaces = build_surfaces(&fonts, context)?;
            let prepared = assets.prepare_overlay(renderer, &surfaces)?;
            *cached = Some((key, prepared));
        }
        if let Some((_, prepared)) = cached.as_ref() {
            renderer.draw_overlay(&target.color_view, &target.depth_view, prepared);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_use_shows_once_per_context_then_persists_and_stays_hidden() {
        let t0 = Instant::now();
        let mut tracker = HintTracker::new(0);

        // Inactive controller never triggers FirstUse hints.
        let (vis, saved) = tracker.update(
            ControllerHintsMode::FirstUse,
            false,
            HintContext::MainMenu,
            t0,
        );
        assert!(!vis);
        assert_eq!(saved, None);

        // First active frame in MainMenu shows for 10s and emits persisted bitmask.
        let (vis, saved) = tracker.update(
            ControllerHintsMode::FirstUse,
            true,
            HintContext::MainMenu,
            t0,
        );
        assert!(vis);
        assert_eq!(saved, Some(HintContext::MainMenu.seen_bit()));

        // Still visible within the 10s window, no redundant persistence.
        let (vis, saved) = tracker.update(
            ControllerHintsMode::FirstUse,
            true,
            HintContext::MainMenu,
            t0 + Duration::from_secs(5),
        );
        assert!(vis);
        assert_eq!(saved, None);

        // Auto-hides after 10s and never returns in MainMenu.
        let (vis, saved) = tracker.update(
            ControllerHintsMode::FirstUse,
            true,
            HintContext::MainMenu,
            t0 + FIRST_USE_DURATION,
        );
        assert!(!vis);
        assert_eq!(saved, None);

        // Entering CityView for the first time shows CityView hints and adds its bit.
        let (vis, saved) = tracker.update(
            ControllerHintsMode::FirstUse,
            true,
            HintContext::CityView { paused: false },
            t0 + Duration::from_secs(12),
        );
        assert!(vis);
        assert_eq!(
            saved,
            Some(
                HintContext::MainMenu.seen_bit()
                    | HintContext::CityView { paused: false }.seen_bit()
            )
        );

        // New session initialized with persisted mask stays completely clean.
        let mut reloaded = HintTracker::new(saved.unwrap());
        let (vis, next_saved) = reloaded.update(
            ControllerHintsMode::FirstUse,
            true,
            HintContext::CityView { paused: false },
            t0 + Duration::from_secs(20),
        );
        assert!(!vis);
        assert_eq!(next_saved, None);
    }

    #[test]
    fn brief_always_off_and_r3_peek_dismiss_behave_cleanly() {
        let t0 = Instant::now();
        let mut tracker = HintTracker::new(0);

        // Brief shows for 8s per context, resets after leaving controller mode.
        assert!(
            tracker
                .update(ControllerHintsMode::Brief, true, HintContext::Auction, t0)
                .0
        );
        assert!(
            !tracker
                .update(
                    ControllerHintsMode::Brief,
                    true,
                    HintContext::Auction,
                    t0 + BRIEF_DURATION
                )
                .0
        );
        // Mouse/keyboard switch resets session mask so picking controller back up shows brief refresher.
        assert!(
            !tracker
                .update(
                    ControllerHintsMode::Brief,
                    false,
                    HintContext::Auction,
                    t0 + Duration::from_secs(9)
                )
                .0
        );
        assert!(
            tracker
                .update(
                    ControllerHintsMode::Brief,
                    true,
                    HintContext::Auction,
                    t0 + Duration::from_secs(10)
                )
                .0
        );

        // R3 dismisses immediately when visible, and peeks for 10s when hidden (even in Off mode).
        tracker.toggle_peek(
            ControllerHintsMode::Brief,
            true,
            HintContext::Auction,
            t0 + Duration::from_secs(11),
        );
        assert!(
            !tracker
                .update(
                    ControllerHintsMode::Brief,
                    true,
                    HintContext::Auction,
                    t0 + Duration::from_secs(11)
                )
                .0
        );

        assert!(
            !tracker
                .update(
                    ControllerHintsMode::Off,
                    true,
                    HintContext::MainMenu,
                    t0 + Duration::from_secs(12)
                )
                .0
        );
        tracker.toggle_peek(
            ControllerHintsMode::Off,
            true,
            HintContext::MainMenu,
            t0 + Duration::from_secs(12),
        );
        assert!(
            tracker
                .update(
                    ControllerHintsMode::Off,
                    true,
                    HintContext::MainMenu,
                    t0 + Duration::from_secs(15)
                )
                .0
        );
        assert!(
            !tracker
                .update(
                    ControllerHintsMode::Off,
                    true,
                    HintContext::MainMenu,
                    t0 + Duration::from_secs(12) + PEEK_DURATION
                )
                .0
        );

        // Always shows even when controller isn't active unless dismissed with R3.
        assert!(
            tracker
                .update(
                    ControllerHintsMode::Always,
                    false,
                    HintContext::MainMenu,
                    t0 + Duration::from_secs(30)
                )
                .0
        );
        tracker.toggle_peek(
            ControllerHintsMode::Always,
            false,
            HintContext::MainMenu,
            t0 + Duration::from_secs(30),
        );
        assert!(
            !tracker
                .update(
                    ControllerHintsMode::Always,
                    false,
                    HintContext::MainMenu,
                    t0 + Duration::from_secs(31)
                )
                .0
        );
    }

    #[test]
    fn paused_bar_clears_original_pause_banner_and_stays_inside_canvas() {
        const {
            assert!(BAR_BOUNDS[0] >= 0. && BAR_BOUNDS[2] <= 640.);
            assert!(BAR_BOUNDS[1] >= 0. && BAR_BOUNDS[3] <= 480.);
            // Original pause banner occupies y = 450..480.
            assert!(PAUSED_BAR_BOUNDS[3] < 450.0);
            assert!(PAUSED_BAR_BOUNDS[1] > 400.0);
            // Non-paused bar stays cleanly below EngineSettingsButton HINT_BOUNDS (y = 443..457).
            assert!(BAR_BOUNDS[1] > 457.0);
        }
    }

    #[test]
    fn every_hint_context_has_non_empty_items() {
        let contexts = [
            HintContext::SplashOrIntro,
            HintContext::MainMenu,
            HintContext::CityView { paused: false },
            HintContext::CityView { paused: true },
            HintContext::StrategicMap { paused: false },
            HintContext::StrategicMap { paused: true },
            HintContext::BuildPlanner {
                grid_step: true,
                can_confirm: false,
                paused: false,
            },
            HintContext::BuildPlanner {
                grid_step: true,
                can_confirm: true,
                paused: false,
            },
            HintContext::BuildPlanner {
                grid_step: false,
                can_confirm: false,
                paused: false,
            },
            HintContext::BuildPlanner {
                grid_step: false,
                can_confirm: true,
                paused: false,
            },
            HintContext::Auction,
            HintContext::BusinessAdjustment { paused: false },
            HintContext::Dialog { paused: false },
        ];
        for ctx in contexts {
            assert!(!ctx.items().is_empty(), "{ctx:?}");
            let total_w: f32 = ctx
                .items()
                .iter()
                .map(|it| badge_width(it.badge) + 4.0 + measure_text_width(it.label))
                .sum::<f32>()
                + 10.0 * ctx.items().len().saturating_sub(1) as f32
                + 18.0;
            assert!(
                total_w <= BAR_BOUNDS[2] - BAR_BOUNDS[0],
                "{ctx:?} hint bar overflows ({total_w}px > {}px)",
                BAR_BOUNDS[2] - BAR_BOUNDS[0]
            );
        }
    }
}

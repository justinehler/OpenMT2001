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

/// Cached GPU renderer for the context-aware controller hint bar.
#[derive(Default)]
pub struct ControllerHintsOverlay {
    cached: RefCell<Option<(CacheKey, PreparedScene)>>,
}

impl ControllerHintsOverlay {
    pub fn should_show(mode: ControllerHintsMode, controller_active: bool) -> bool {
        match mode {
            ControllerHintsMode::Auto => controller_active,
            ControllerHintsMode::Always => true,
            ControllerHintsMode::Off => false,
        }
    }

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
    fn visibility_policy_matches_auto_always_and_off() {
        assert!(!ControllerHintsOverlay::should_show(
            ControllerHintsMode::Auto,
            false
        ));
        assert!(ControllerHintsOverlay::should_show(
            ControllerHintsMode::Auto,
            true
        ));
        assert!(ControllerHintsOverlay::should_show(
            ControllerHintsMode::Always,
            false
        ));
        assert!(!ControllerHintsOverlay::should_show(
            ControllerHintsMode::Off,
            true
        ));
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

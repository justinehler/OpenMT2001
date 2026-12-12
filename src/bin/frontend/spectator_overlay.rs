//! Unobtrusive read-only `"SPECTATING"` HUD pill shown during live spectated
//! multiplayer matches.
//!
//! Positioned in the top-center of the 640x480 logical UI canvas, strictly clear
//! of the `F3` FPS pill (`[466, 6, 634, 25]`), screenshot toast
//! (`[344, 30, 634, 50]`), and bottom quick-save banner (`[8, 396, 632, 472]`).
//! Completely non-interactive and a strict no-op when not spectating.
use crate::{
    frame_target::FrameTarget,
    settings_menu::{Assets as SettingsAssets, OverlayFonts},
    ui::Surface,
};
use openmt2001::render::{PreparedScene, Renderer};
use std::cell::RefCell;

/// Display text rendered inside the spectator HUD pill.
pub const LABEL: &str = "SPECTATING";

/// Logical 640x480 bounds of the top-center `"SPECTATING"` pill.
pub const PILL_BOUNDS: [f32; 4] = [264., 6., 376., 25.];

/// Read-only UI guard: returns `true` when local gameplay mutations (building,
/// business edits, property offers, event cards, auction bids, chat, saves,
/// speed changes) must be suppressed because this client is spectating.
pub const fn blocks_gameplay_mutation(spectating: bool) -> bool {
    spectating
}

/// Build the 2D overlay surfaces for the translucent `"SPECTATING"` pill.
pub fn build_surfaces(fonts: &OverlayFonts<'_>) -> Result<Vec<Surface>, String> {
    let [l, t, r, b] = PILL_BOUNDS;
    let mut art = Surface::solid();
    // Translucent dark navy background matching the engine HUD pill family.
    art.rect([l, t, r, b], [0xc80d1424; 4]);
    // Crisp 1px border frame.
    let border = 0xd0487898;
    art.rect([l, t, r, t + 1.], [border; 4]);
    art.rect([l, b - 1., r, b], [border; 4]);
    art.rect([l, t, l + 1., b], [border; 4]);
    art.rect([r - 1., t, r, b], [border; 4]);
    // Subtle cyan spectator accent strip on the left edge.
    art.rect([l + 1., t + 1., l + 3.5, b - 1.], [0xff4fd8ff; 4]);

    let mut text_pages = fonts.small.to_vec();
    let encoded: Vec<u8> = LABEL
        .bytes()
        .map(|byte| {
            if (32..=126).contains(&byte) {
                byte - 32
            } else {
                b'?' - 32
            }
        })
        .collect();
    let encoded = crate::ui::supported_text(fonts.small_tab, &encoded)?;
    crate::ui::text_widget_style9(
        &mut text_pages,
        fonts.small_tab,
        &encoded,
        [l + 5., t + 1., r - 3., b - 1.],
        0xffdff6ff,
    )?;

    let mut surfaces = vec![art];
    surfaces.extend(text_pages);
    Ok(surfaces)
}

/// Non-interactive `"SPECTATING"` HUD pill attached to `Intro`.
#[derive(Default)]
pub struct SpectatorOverlay {
    prepared: RefCell<Option<PreparedScene>>,
}

impl SpectatorOverlay {
    pub fn new() -> Self {
        Self::default()
    }

    /// Draw the `"SPECTATING"` pill when `active` is true; otherwise drop any
    /// cached GPU overlay and emit zero draws.
    pub fn draw(
        &self,
        active: bool,
        assets: &SettingsAssets,
        renderer: &Renderer,
        target: &FrameTarget,
    ) -> Result<(), String> {
        let mut prepared = self.prepared.borrow_mut();
        if !active {
            *prepared = None;
            return Ok(());
        }
        if prepared.is_none() {
            let surfaces = build_surfaces(&assets.overlay_fonts())?;
            *prepared = Some(assets.prepare_overlay(renderer, &surfaces)?);
        }
        if let Some(scene) = prepared.as_ref() {
            renderer.draw_overlay(&target.color_view, &target.depth_view, scene);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SyntheticFonts {
        title: Vec<Surface>,
        title_tab: Vec<u8>,
        body: Vec<Surface>,
        body_tab: Vec<u8>,
        small: Vec<Surface>,
        small_tab: Vec<u8>,
    }

    impl SyntheticFonts {
        fn new() -> Self {
            Self {
                title: vec![Surface::solid(); 2],
                title_tab: crate::ui::synthetic_text_font(11, 14),
                body: vec![Surface::solid(); 2],
                body_tab: crate::ui::synthetic_text_font(7, 10),
                small: vec![Surface::solid(); 2],
                small_tab: crate::ui::synthetic_text_font(5, 8),
            }
        }

        fn as_overlay_fonts(&self) -> OverlayFonts<'_> {
            OverlayFonts {
                title: &self.title,
                title_tab: &self.title_tab,
                body: &self.body,
                body_tab: &self.body_tab,
                small: &self.small,
                small_tab: &self.small_tab,
            }
        }
    }

    fn rects_overlap(a: [f32; 4], b: [f32; 4]) -> bool {
        a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
    }

    #[test]
    fn spectator_pill_bounds_clear_fps_toast_and_quicksave_banner() {
        let fps_pill = crate::fps_overlay::PILL_BOUNDS;
        let screenshot_toast = [344., 30., 634., 50.];
        let quicksave_banner = [8., 396., 632., 472.];
        assert!(
            !rects_overlap(PILL_BOUNDS, fps_pill),
            "spectator pill overlaps F3 FPS pill"
        );
        assert!(
            !rects_overlap(PILL_BOUNDS, screenshot_toast),
            "spectator pill overlaps screenshot toast"
        );
        assert!(
            !rects_overlap(PILL_BOUNDS, quicksave_banner),
            "spectator pill overlaps bottom quick-save banner"
        );
        const {
            assert!(PILL_BOUNDS[0] >= 0. && PILL_BOUNDS[2] <= 640.);
            assert!(PILL_BOUNDS[1] >= 0. && PILL_BOUNDS[3] <= 480.);
        }
    }

    #[test]
    fn build_surfaces_renders_spectating_pill_within_logical_canvas() {
        let synthetic = SyntheticFonts::new();
        let surfaces = build_surfaces(&synthetic.as_overlay_fonts()).unwrap();
        assert!(!surfaces.is_empty());
        assert!(!surfaces[0].vertices.is_empty());
        assert!(surfaces[0].alpha.iter().any(|&a| a > 0 && a < 255));
        let glyph_verts: usize = surfaces[1..].iter().map(|s| s.vertices.len()).sum();
        assert_eq!(glyph_verts, LABEL.len() * 6);
        for surface in &surfaces {
            for v in &surface.vertices {
                assert!(v[0] >= 0. && v[0] <= 640., "x out of bounds: {}", v[0]);
                assert!(v[1] >= 0. && v[1] <= 480., "y out of bounds: {}", v[1]);
            }
        }
    }

    #[test]
    fn read_only_guard_blocks_mutations_only_while_spectating() {
        assert!(blocks_gameplay_mutation(true));
        assert!(!blocks_gameplay_mutation(false));
    }
}

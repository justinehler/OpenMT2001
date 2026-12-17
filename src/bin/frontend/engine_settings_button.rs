//! A visible way into Engine Settings from the screens where players look for
//! graphics options: the main menu and the Options screens (from the menu and
//! in a game). The caller says whether one of those screens is showing; with
//! none showing nothing is drawn and no click is taken, so live city frames stay
//! exactly as the original draws them.
//!
//! The pill sits in the bottom-right corner of the 640x480 UI canvas, clear of
//! the original title art, buttons and frame on every one of those screens.
use crate::{
    engine_settings_ui::{SHORTCUT_LABEL, button_color, draw_ascii_style9, draw_border, in_bounds},
    settings_menu::{Assets as SettingsAssets, OverlayFonts},
    ui::Surface,
};
use openmt2001::render::{PreparedScene, Renderer};

/// Label on the button.
pub const LABEL: &str = "Engine Settings";
/// Logical 640x480 bounds of the clickable pill.
pub const BUTTON_BOUNDS: [f32; 4] = [468., 416., 612., 442.];
/// Where the keyboard shortcut is spelled out, just under the pill.
pub const HINT_BOUNDS: [f32; 4] = [468., 443., 612., 457.];

/// What a left-button event did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Not ours: the screen underneath gets the event.
    Ignored,
    /// Ours (a press, or a release that did not complete a click): swallow it.
    Taken,
    /// A full click on the button: open Engine Settings.
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Look {
    hovered: bool,
    pressed: bool,
    settings_generation: u64,
}

#[derive(Default)]
pub struct EngineSettingsButton {
    pointer: Option<[f32; 2]>,
    pressed: bool,
    prepared: Option<(Look, PreparedScene)>,
}

impl EngineSettingsButton {
    /// The pointer in the logical 640x480 UI space, or `None` once it left.
    pub fn pointer(&mut self, pointer: Option<[f32; 2]>) {
        self.pointer = pointer;
    }

    fn over(&self) -> bool {
        self.pointer
            .is_some_and(|point| in_bounds(point, BUTTON_BOUNDS))
    }

    /// Whether the pointer is on the button while it is on screen.
    pub fn hovered(&self, available: bool) -> bool {
        available && self.over()
    }

    /// A left-button press or release. A click is press and release on the
    /// button while it is showing; a press that began elsewhere never opens it.
    pub fn mouse_left(&mut self, down: bool, available: bool) -> Click {
        if down {
            self.pressed = available && self.over();
            return if self.pressed {
                Click::Taken
            } else {
                Click::Ignored
            };
        }
        if !std::mem::take(&mut self.pressed) {
            return Click::Ignored;
        }
        if available && self.over() {
            Click::Open
        } else {
            Click::Taken
        }
    }

    pub fn cancel_press(&mut self) {
        self.pressed = false;
    }

    fn look(&self, available: bool, settings_generation: u64) -> Look {
        Look {
            hovered: self.hovered(available),
            pressed: self.pressed && self.over(),
            settings_generation,
        }
    }

    /// The pill and its shortcut hint (pure CPU, testable without a GPU).
    pub fn build_surfaces(
        fonts: &OverlayFonts<'_>,
        hovered: bool,
        pressed: bool,
    ) -> Result<Vec<Surface>, String> {
        let mut art = Surface::solid();
        let fill = button_color(0xf0162238, hovered, pressed);
        art.rect(BUTTON_BOUNDS, [fill; 4]);
        draw_border(
            &mut art,
            BUTTON_BOUNDS,
            if hovered { 0xff3afd87 } else { 0xff5a7599 },
        );
        let mut body = fonts.body.to_vec();
        let mut small = fonts.small.to_vec();
        draw_ascii_style9(&mut body, fonts.body_tab, LABEL, BUTTON_BOUNDS, 0xffffffff)?;
        draw_ascii_style9(
            &mut small,
            fonts.small_tab,
            SHORTCUT_LABEL,
            HINT_BOUNDS,
            0xffd4c2f5,
        )?;
        let mut surfaces = vec![art];
        surfaces.extend(body);
        surfaces.extend(small);
        Ok(surfaces)
    }

    /// Draw the button when `available`; otherwise draw nothing at all.
    pub fn draw(
        &mut self,
        available: bool,
        assets: &SettingsAssets,
        renderer: &Renderer,
        color_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
    ) -> Result<(), String> {
        if !available {
            self.prepared = None;
            return Ok(());
        }
        let look = self.look(true, renderer.settings_generation());
        if self.prepared.as_ref().is_none_or(|(old, _)| *old != look) {
            let surfaces =
                Self::build_surfaces(&assets.overlay_fonts(), look.hovered, look.pressed)?;
            self.prepared = Some((look, assets.prepare_overlay(renderer, &surfaces)?));
        }
        if let Some((_, scene)) = &self.prepared {
            renderer.draw_overlay(color_view, depth_view, scene);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn center() -> [f32; 2] {
        [
            (BUTTON_BOUNDS[0] + BUTTON_BOUNDS[2]) * 0.5,
            (BUTTON_BOUNDS[1] + BUTTON_BOUNDS[3]) * 0.5,
        ]
    }

    #[test]
    fn a_click_on_the_visible_button_opens_engine_settings() {
        let mut button = EngineSettingsButton::default();
        button.pointer(Some(center()));
        assert!(button.hovered(true));
        assert_eq!(button.mouse_left(true, true), Click::Taken);
        assert_eq!(button.mouse_left(false, true), Click::Open);
        // The click is spent: a stray release does nothing.
        assert_eq!(button.mouse_left(false, true), Click::Ignored);
    }

    #[test]
    fn nothing_is_taken_or_hovered_while_no_menu_or_options_screen_shows() {
        // Live city gameplay: the button is not there, so every click is the
        // city's and the pointer is never "over" anything.
        let mut button = EngineSettingsButton::default();
        button.pointer(Some(center()));
        assert!(!button.hovered(false));
        assert_eq!(button.mouse_left(true, false), Click::Ignored);
        assert_eq!(button.mouse_left(false, false), Click::Ignored);
    }

    #[test]
    fn a_press_elsewhere_or_a_drag_off_never_opens_it() {
        let mut button = EngineSettingsButton::default();
        // Press away from the button, release on it.
        button.pointer(Some([100., 100.]));
        assert_eq!(button.mouse_left(true, true), Click::Ignored);
        button.pointer(Some(center()));
        assert_eq!(button.mouse_left(false, true), Click::Ignored);
        // Press on it, drag off, release: swallowed, not opened.
        assert_eq!(button.mouse_left(true, true), Click::Taken);
        button.pointer(Some([100., 100.]));
        assert_eq!(button.mouse_left(false, true), Click::Taken);
        // Press on it, the screen goes away before the release: swallowed.
        button.pointer(Some(center()));
        assert_eq!(button.mouse_left(true, true), Click::Taken);
        assert_eq!(button.mouse_left(false, false), Click::Taken);
        // The pointer leaving the window cancels a pending click.
        assert_eq!(button.mouse_left(true, true), Click::Taken);
        button.pointer(None);
        assert_eq!(button.mouse_left(false, true), Click::Taken);
        button.pointer(Some(center()));
        assert_eq!(button.mouse_left(true, true), Click::Taken);
        button.cancel_press();
        assert_eq!(button.mouse_left(false, true), Click::Ignored);
    }

    #[test]
    fn the_button_stays_in_the_ui_canvas_and_clear_of_the_original_widgets() {
        let inside = |bounds: [f32; 4]| {
            bounds[0] >= 20. && bounds[1] >= 20. && bounds[2] <= 619. && bounds[3] <= 459.
        };
        assert!(inside(BUTTON_BOUNDS) && inside(HINT_BOUNDS));
        const {
            assert!(BUTTON_BOUNDS[3] < HINT_BOUNDS[1]);
        }
        // Measured against the original panels: the lowest widget on the main
        // menu ends at y=395.7 (its logos sit left of x=415) and the lowest
        // Options widget over this corner at y=368.4 (x 428..522); Back
        // buttons end at x=381.
        const {
            assert!(BUTTON_BOUNDS[1] > 395.75);
        }
        const {
            assert!(BUTTON_BOUNDS[0] > 414.8);
        }
        // The corner FPS pill lives at the top.
        const {
            assert!(BUTTON_BOUNDS[1] > crate::fps_overlay::PILL_BOUNDS[3]);
        }
    }

    #[test]
    fn surfaces_draw_the_label_and_the_shortcut_hint() {
        let page = vec![Surface::solid(); 2];
        let title_tab = crate::ui::synthetic_text_font(11, 14);
        let body_tab = crate::ui::synthetic_text_font(7, 10);
        let small_tab = crate::ui::synthetic_text_font(4, 7);
        let fonts = OverlayFonts {
            title: &page,
            title_tab: &title_tab,
            body: &page,
            body_tab: &body_tab,
            small: &page,
            small_tab: &small_tab,
        };
        for (hovered, pressed) in [(false, false), (true, false), (true, true)] {
            let surfaces = EngineSettingsButton::build_surfaces(&fonts, hovered, pressed).unwrap();
            assert!(!surfaces[0].vertices.is_empty());
            assert!(surfaces[1..].iter().any(|s| !s.vertices.is_empty()));
        }
        assert_eq!(LABEL, "Engine Settings");
        assert_eq!(
            SHORTCUT_LABEL,
            if cfg!(target_os = "macos") {
                "Cmd+, / F10"
            } else {
                "Ctrl+, / F10"
            }
        );
    }
}

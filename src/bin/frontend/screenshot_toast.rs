//! Timed HUD toast for `Alt+F5` and `F12` screenshot captures.
//!
//! Renders a compact, non-interactive 3-second notification in the top-right
//! corner just below the `F3` FPS pill (and well clear of the bottom `F5`/`F9`
//! quick-save banner). Captures always run BEFORE recording or drawing the
//! toast so the toast is never baked into the saved screenshot pixels.
use crate::{
    frame_target::FrameTarget,
    settings_menu::{Assets as SettingsAssets, OverlayFonts},
    ui::Surface,
};
use openmt2001::render::{PreparedScene, Renderer};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use winit::{
    event::{ElementState, WindowEvent},
    keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey},
};

/// Duration the screenshot confirmation or error toast stays on screen.
pub const TOAST_DURATION: Duration = Duration::from_secs(3);

/// Logical 640x480 bounds of the screenshot HUD toast: top-right, right-aligned
/// with `fps_overlay::PILL_BOUNDS` (`[466, 6, 634, 25]`) with a 5px vertical
/// gap below it and well above the bottom notice/quicksave strip (`y >= 396`).
pub const TOAST_BOUNDS: [f32; 4] = [344., 30., 634., 50.];

const SAVED_PREFIX: &str = "Saved ";
const FAILED_PREFIX: &str = "Screenshot failed: ";
const MAX_FILENAME_CHARS: usize = 40;
const MAX_REASON_CHARS: usize = 30;
const MAX_RENDERED_CHARS: usize = 52;

/// Whether a window event triggers the unmodified `F12` screenshot shortcut.
/// Callers must gate this on `!text_focused` so typing in text fields is never
/// interrupted.
pub fn is_f12_screenshot_key(event: &WindowEvent, modifiers: ModifiersState) -> bool {
    let WindowEvent::KeyboardInput {
        event,
        is_synthetic,
        ..
    } = event
    else {
        return false;
    };
    is_f12_key(
        event.physical_key,
        &event.logical_key,
        event.state,
        event.repeat,
        *is_synthetic,
        modifiers,
    )
}

pub fn is_f12_key(
    physical_key: PhysicalKey,
    logical_key: &Key,
    state: ElementState,
    repeat: bool,
    is_synthetic: bool,
    modifiers: ModifiersState,
) -> bool {
    if state != ElementState::Pressed || repeat || is_synthetic || !modifiers.is_empty() {
        return false;
    }
    matches!(physical_key, PhysicalKey::Code(KeyCode::F12))
        || matches!(logical_key, Key::Named(NamedKey::F12))
}

/// Sanitize a saved screenshot path down to a clean, printable ASCII basename
/// without directory traversal, path separators, or control characters.
pub fn sanitize_filename(path: &Path) -> String {
    let raw = path
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_control() || matches!(ch, '/' | '\\') {
            continue;
        }
        if ch.is_ascii_graphic() || ch == ' ' {
            cleaned.push(ch);
        } else {
            cleaned.push('?');
        }
    }
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return "screenshot".into();
    }
    truncate_filename(trimmed, MAX_FILENAME_CHARS)
}

fn truncate_filename(name: &str, max_len: usize) -> String {
    if name.len() <= max_len {
        return name.to_owned();
    }
    if max_len <= 3 {
        return name.chars().take(max_len).collect();
    }
    // Preserve a short extension like `.tga` or `.png` when truncating.
    if let Some(dot) = name.rfind('.') {
        let ext = &name[dot..];
        if ext.len() > 1 && ext.len() <= 6 && dot > 0 && max_len > ext.len() + 3 {
            let keep = max_len - ext.len() - 3;
            return format!("{}...{ext}", &name[..keep]);
        }
    }
    format!("{}...", &name[..max_len - 3])
}

/// Sanitize a screenshot failure reason into a single bounded ASCII line.
pub fn sanitize_reason(reason: &str) -> String {
    let mut cleaned = String::with_capacity(reason.len());
    let mut pending_space = false;
    for ch in reason.chars() {
        if ch.is_control() || ch.is_whitespace() {
            pending_space = !cleaned.is_empty();
            continue;
        }
        if pending_space {
            cleaned.push(' ');
            pending_space = false;
        }
        if ch.is_ascii_graphic() {
            cleaned.push(ch);
        } else {
            cleaned.push('?');
        }
    }
    if cleaned.is_empty() {
        return "unknown error".into();
    }
    if cleaned.len() <= MAX_REASON_CHARS {
        cleaned
    } else {
        format!("{}...", &cleaned[..MAX_REASON_CHARS - 3])
    }
}

/// Format the HUD message shown after a screenshot is written to `path`.
pub fn format_saved_message(path: &Path) -> String {
    format!("{SAVED_PREFIX}{}", sanitize_filename(path))
}

/// Format the HUD message shown when screenshot capture or writing fails.
pub fn format_failed_message(reason: &str) -> String {
    format!("{FAILED_PREFIX}{}", sanitize_reason(reason))
}

/// Visual tone of the screenshot toast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Saved,
    Failed,
}

/// Timed state for the screenshot HUD toast.
#[derive(Clone, Debug, Default)]
pub struct ScreenshotToast {
    active: Option<(ToastKind, String, Instant)>,
}

impl ScreenshotToast {
    pub fn show_saved(&mut self, path: &Path, now: Instant) {
        self.active = Some((ToastKind::Saved, format_saved_message(path), now));
    }

    pub fn show_failed(&mut self, reason: &str, now: Instant) {
        self.active = Some((ToastKind::Failed, format_failed_message(reason), now));
    }

    pub fn record_outcome(&mut self, outcome: &Result<PathBuf, String>, now: Instant) {
        match outcome {
            Ok(path) => self.show_saved(path, now),
            Err(reason) => self.show_failed(reason, now),
        }
    }

    pub fn active(&self, now: Instant) -> Option<(ToastKind, &str)> {
        let (kind, message, shown) = self.active.as_ref()?;
        (now.saturating_duration_since(*shown) < TOAST_DURATION)
            .then_some((*kind, message.as_str()))
    }

    pub fn clear(&mut self) {
        self.active = None;
    }
}

/// Execute `capture` against the clean framebuffer FIRST, then record the
/// resulting toast AFTER capture completes. Enforces that a newly triggered
/// toast can never appear inside its own captured screenshot.
pub fn capture_then_toast<F>(
    toast: &mut ScreenshotToast,
    now: impl FnOnce() -> Instant,
    capture: F,
) -> Result<PathBuf, String>
where
    F: FnOnce() -> Result<PathBuf, String>,
{
    let outcome = capture();
    toast.record_outcome(&outcome, now());
    outcome
}

/// Build the 2D overlay surfaces for the translucent screenshot HUD toast.
pub fn build_surfaces(
    fonts: &OverlayFonts<'_>,
    kind: ToastKind,
    message: &str,
) -> Result<Vec<Surface>, String> {
    let [l, t, r, b] = TOAST_BOUNDS;
    let mut art = Surface::solid();
    // Translucent dark navy background matching F3 FPS pill.
    art.rect([l, t, r, b], [0xd40d1424; 4]);
    let (border, accent, text_color) = match kind {
        ToastKind::Saved => (0xd8405a78, 0xff3afd87, 0xfff0f6fc),
        ToastKind::Failed => (0xd88c3844, 0xffff6b6b, 0xffffd6d6),
    };
    art.rect([l, t, r, t + 1.], [border; 4]);
    art.rect([l, b - 1., r, b], [border; 4]);
    art.rect([l, t, l + 1., b], [border; 4]);
    art.rect([r - 1., t, r, b], [border; 4]);
    // Crisp left accent bar distinguishing success vs failure at a glance.
    art.rect([l + 1., t + 1., l + 3.5, b - 1.], [accent; 4]);

    let mut text_pages = fonts.small.to_vec();
    let encoded: Vec<u8> = message
        .bytes()
        .take(MAX_RENDERED_CHARS)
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
        [l + 6., t + 1., r - 4., b - 1.],
        text_color,
    )?;

    let mut surfaces = vec![art];
    surfaces.extend(text_pages);
    Ok(surfaces)
}

/// Non-interactive timed HUD toast overlay drawn after frame capture.
/// Emits zero GPU draws when no toast is active.
#[derive(Default)]
pub struct ScreenshotToastOverlay {
    prepared: RefCell<Option<(ToastKind, String, PreparedScene)>>,
}

impl ScreenshotToastOverlay {
    pub fn draw(
        &self,
        toast: &ScreenshotToast,
        now: Instant,
        assets: &SettingsAssets,
        renderer: &Renderer,
        target: &FrameTarget,
    ) -> Result<(), String> {
        let mut prepared = self.prepared.borrow_mut();
        let Some((kind, message)) = toast.active(now) else {
            *prepared = None;
            return Ok(());
        };
        if prepared
            .as_ref()
            .is_none_or(|(old_kind, old_msg, _)| *old_kind != kind || old_msg != message)
        {
            let surfaces = build_surfaces(&assets.overlay_fonts(), kind, message)?;
            let scene = assets.prepare_overlay(renderer, &surfaces)?;
            *prepared = Some((kind, message.to_owned(), scene));
        }
        if let Some((_, _, scene)) = prepared.as_ref() {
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
    fn formats_saved_and_failed_messages_cleanly() {
        assert_eq!(
            format_saved_message(Path::new("/tmp/screenshots/tycoon0007.tga")),
            "Saved tycoon0007.tga"
        );
        assert_eq!(
            format_saved_message(Path::new("captures/city_view.png")),
            "Saved city_view.png"
        );
        assert_eq!(
            format_failed_message("Permission denied"),
            "Screenshot failed: Permission denied"
        );
        assert_eq!(
            format_failed_message("  disk full\n\ttry again  "),
            "Screenshot failed: disk full try again"
        );
        assert_eq!(
            format_failed_message("   \n\t "),
            "Screenshot failed: unknown error"
        );
    }

    #[test]
    fn filename_sanitization_strips_directories_controls_and_truncates_safely() {
        assert_eq!(
            sanitize_filename(Path::new("/Users/player/Library/tycoon0042.tga")),
            "tycoon0042.tga"
        );
        assert_eq!(
            sanitize_filename(Path::new("shot\n\r\t01.png")),
            "shot01.png"
        );
        assert_eq!(
            sanitize_filename(Path::new("cafe\u{00e9}.png")),
            "cafe?.png"
        );
        assert_eq!(sanitize_filename(Path::new("")), "screenshot");
        assert_eq!(sanitize_filename(Path::new("/")), "screenshot");
        assert_eq!(sanitize_filename(Path::new("..")), "screenshot");

        let long_name = format!("{}.png", "a".repeat(60));
        let sanitized = sanitize_filename(Path::new(&long_name));
        assert!(sanitized.len() <= MAX_FILENAME_CHARS);
        assert!(
            sanitized.ends_with(".png"),
            "extension preserved: {sanitized}"
        );
        assert!(sanitized.contains("..."));
    }

    #[test]
    fn toast_expires_strictly_at_three_seconds_and_replaces_cleanly() {
        let mut toast = ScreenshotToast::default();
        let t0 = Instant::now();
        assert!(toast.active(t0).is_none());

        toast.show_saved(Path::new("tycoon0000.tga"), t0);
        assert_eq!(
            toast.active(t0),
            Some((ToastKind::Saved, "Saved tycoon0000.tga"))
        );
        assert_eq!(
            toast.active(t0 + Duration::from_millis(2_999)),
            Some((ToastKind::Saved, "Saved tycoon0000.tga"))
        );
        assert!(toast.active(t0 + TOAST_DURATION).is_none());
        assert!(toast.active(t0 + Duration::from_secs(5)).is_none());

        // A later failure replaces the message and resets the 3s clock.
        let t1 = t0 + Duration::from_secs(2);
        toast.show_failed("read-only filesystem", t1);
        assert_eq!(
            toast.active(t1 + Duration::from_secs(2)),
            Some((ToastKind::Failed, "Screenshot failed: read-only filesystem"))
        );
        assert!(toast.active(t1 + TOAST_DURATION).is_none());
    }

    #[test]
    fn capture_runs_before_toast_is_recorded() {
        let mut toast = ScreenshotToast::default();
        let t0 = Instant::now();
        let steps = RefCell::new(Vec::new());

        // Capture observes clean state (toast not yet set); toast becomes active only after capture returns.
        let result = capture_then_toast(
            &mut toast,
            || {
                steps.borrow_mut().push("timestamp");
                t0
            },
            || {
                steps.borrow_mut().push("capture");
                Ok(PathBuf::from("tycoon0001.tga"))
            },
        );
        assert_eq!(result, Ok(PathBuf::from("tycoon0001.tga")));
        assert_eq!(*steps.borrow(), vec!["capture", "timestamp"]);
        assert_eq!(
            toast.active(t0),
            Some((ToastKind::Saved, "Saved tycoon0001.tga"))
        );

        // Failure path also records strictly after capture finishes.
        let fail_steps = RefCell::new(Vec::new());
        let err = capture_then_toast(
            &mut toast,
            || {
                fail_steps.borrow_mut().push("timestamp");
                t0 + Duration::from_secs(1)
            },
            || {
                fail_steps.borrow_mut().push("capture");
                Err("No space left on device".into())
            },
        );
        assert!(err.is_err());
        assert_eq!(*fail_steps.borrow(), vec!["capture", "timestamp"]);
        assert_eq!(
            toast.active(t0 + Duration::from_secs(1)),
            Some((
                ToastKind::Failed,
                "Screenshot failed: No space left on device"
            ))
        );
    }

    #[test]
    fn f12_hotkey_requires_unmodified_non_repeat_non_synthetic_press() {
        let f12 = Key::Named(NamedKey::F12);
        let none = ModifiersState::empty();

        assert!(is_f12_key(
            PhysicalKey::Code(KeyCode::F12),
            &f12,
            ElementState::Pressed,
            false,
            false,
            none
        ));
        // Reject releases, repeats, synthetic focus presses, and any modifier.
        for (state, repeat, synthetic) in [
            (ElementState::Released, false, false),
            (ElementState::Pressed, true, false),
            (ElementState::Pressed, false, true),
        ] {
            assert!(!is_f12_key(
                PhysicalKey::Code(KeyCode::F12),
                &f12,
                state,
                repeat,
                synthetic,
                none
            ));
        }
        for modifier in [
            ModifiersState::SHIFT,
            ModifiersState::CONTROL,
            ModifiersState::ALT,
            ModifiersState::SUPER,
        ] {
            assert!(!is_f12_key(
                PhysicalKey::Code(KeyCode::F12),
                &f12,
                ElementState::Pressed,
                false,
                false,
                modifier
            ));
        }
        assert!(!is_f12_key(
            PhysicalKey::Code(KeyCode::F5),
            &Key::Named(NamedKey::F5),
            ElementState::Pressed,
            false,
            false,
            none
        ));
    }

    #[test]
    fn toast_surfaces_stay_in_bounds_and_never_collide_with_fps_pill_or_quicksave_banner() {
        let [l, t, r, b] = TOAST_BOUNDS;
        assert!(l >= 0. && r <= 640. && t >= 0. && b <= 480.);
        assert!(!rects_overlap(
            TOAST_BOUNDS,
            crate::fps_overlay::PILL_BOUNDS
        ));
        let quicksave_banner_bounds = [8., 396., 632., 472.];
        assert!(!rects_overlap(TOAST_BOUNDS, quicksave_banner_bounds));

        let synthetic = SyntheticFonts::new();
        let fonts = synthetic.as_overlay_fonts();
        for (kind, msg) in [
            (ToastKind::Saved, "Saved tycoon0000.tga"),
            (ToastKind::Failed, "Screenshot failed: Permission denied"),
        ] {
            let surfaces = build_surfaces(&fonts, kind, msg).unwrap();
            assert!(!surfaces.is_empty());
            assert!(surfaces[0].alpha.iter().any(|&a| a > 0 && a < 255));
            assert!(surfaces[1..].iter().any(|s| !s.vertices.is_empty()));
            for surface in &surfaces {
                for v in &surface.vertices {
                    assert!(v[0] >= 0. && v[0] <= 640., "x out of bounds: {}", v[0]);
                    assert!(v[1] >= 0. && v[1] <= 480., "y out of bounds: {}", v[1]);
                }
            }
        }
    }
}

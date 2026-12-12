//! Optional corner FPS and frame-time HUD (`F3` toggle, OFF by default).
//!
//! Renders a compact, translucent corner readout using the engine's existing
//! 2D UI overlay surfaces and fonts. Completely non-interactive so it never
//! interferes with gameplay clicks, and a strict no-op when disabled so
//! `Preset::Original` pixel-parity output is untouched.
use crate::{
    frame_target::FrameTarget,
    settings_menu::{Assets as SettingsAssets, OverlayFonts},
    ui::Surface,
};
use openmt2001::render::{PreparedScene, Renderer};
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

const WINDOW_SAMPLES: usize = 30;
const REFRESH_INTERVAL: Duration = Duration::from_millis(250);
const MIN_VALID_DELTA: Duration = Duration::from_micros(100);
const MAX_VALID_DELTA: Duration = Duration::from_secs(2);
const PLACEHOLDER_READOUT: &str = "--.- fps | --.- ms";

/// Logical 640x480 bounds of the corner FPS/frame-time pill (top-right).
pub const PILL_BOUNDS: [f32; 4] = [466., 6., 634., 25.];

/// Rolling frame-time sampler with throttled display refresh.
#[derive(Clone, Debug)]
pub struct FpsCounter {
    samples: [Duration; WINDOW_SAMPLES],
    count: usize,
    cursor: usize,
    last_frame: Option<Instant>,
    last_publish: Option<Instant>,
    readout: String,
}

impl Default for FpsCounter {
    fn default() -> Self {
        Self::new()
    }
}

impl FpsCounter {
    pub fn new() -> Self {
        Self {
            samples: [Duration::ZERO; WINDOW_SAMPLES],
            count: 0,
            cursor: 0,
            last_frame: None,
            last_publish: None,
            readout: PLACEHOLDER_READOUT.into(),
        }
    }

    pub fn reset(&mut self) {
        self.count = 0;
        self.cursor = 0;
        self.last_frame = None;
        self.last_publish = None;
        self.readout = PLACEHOLDER_READOUT.into();
    }

    /// Record a frame timestamp from the real clock.
    pub fn record_frame(&mut self, now: Instant) {
        if let Some(previous) = self.last_frame {
            let delta = now.saturating_duration_since(previous);
            self.record_delta(delta, now);
        }
        self.last_frame = Some(now);
    }

    /// Record a single frame duration at `now`, updating the cached readout
    /// immediately on the first sample and at most every `REFRESH_INTERVAL` after.
    pub fn record_delta(&mut self, delta: Duration, now: Instant) {
        if delta < MIN_VALID_DELTA || delta > MAX_VALID_DELTA {
            return;
        }
        self.samples[self.cursor] = delta;
        self.cursor = (self.cursor + 1) % WINDOW_SAMPLES;
        if self.count < WINDOW_SAMPLES {
            self.count += 1;
        }
        let should_publish = self
            .last_publish
            .is_none_or(|last| now.saturating_duration_since(last) >= REFRESH_INTERVAL);
        if should_publish {
            self.refresh_readout(now);
        }
    }

    fn refresh_readout(&mut self, now: Instant) {
        if let (Some(fps), Some(ms)) = (self.fps(), self.average_frame_time_ms()) {
            self.readout = format_readout(fps, ms);
            self.last_publish = Some(now);
        }
    }

    pub fn average_frame_time_ms(&self) -> Option<f64> {
        if self.count == 0 {
            return None;
        }
        let total_secs: f64 = self.samples[..self.count]
            .iter()
            .map(Duration::as_secs_f64)
            .sum();
        let avg_ms = (total_secs / self.count as f64) * 1000.0;
        (avg_ms.is_finite() && avg_ms > 0.0).then_some(avg_ms)
    }

    pub fn fps(&self) -> Option<f64> {
        let ms = self.average_frame_time_ms()?;
        let fps = 1000.0 / ms;
        fps.is_finite().then_some(fps)
    }

    pub fn formatted_readout(&self) -> &str {
        &self.readout
    }
}

pub fn format_readout(fps: f64, frame_ms: f64) -> String {
    format!("{fps:.1} fps | {frame_ms:.1} ms")
}

/// Build the 2D overlay surfaces for the translucent corner pill.
pub fn build_surfaces(fonts: &OverlayFonts<'_>, readout: &str) -> Result<Vec<Surface>, String> {
    let [l, t, r, b] = PILL_BOUNDS;
    let mut art = Surface::solid();
    // Translucent dark navy background.
    art.rect([l, t, r, b], [0xc80d1424; 4]);
    // Crisp 1px border frame.
    let border = 0xd0405a78;
    art.rect([l, t, r, t + 1.], [border; 4]);
    art.rect([l, b - 1., r, b], [border; 4]);
    art.rect([l, t, l + 1., b], [border; 4]);
    art.rect([r - 1., t, r, b], [border; 4]);
    // Subtle mint accent strip on left edge.
    art.rect([l + 1., t + 1., l + 3.5, b - 1.], [0xff3afd87; 4]);

    let mut text_pages = fonts.small.to_vec();
    let encoded: Vec<u8> = readout
        .bytes()
        .take(40)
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
        0xfff0f6fc,
    )?;

    let mut surfaces = vec![art];
    surfaces.extend(text_pages);
    Ok(surfaces)
}

#[derive(Default)]
struct OverlayState {
    counter: FpsCounter,
    prepared: Option<(String, PreparedScene)>,
}

/// Non-interactive corner FPS/frame-time HUD attached to `Intro`.
pub struct FpsOverlay {
    enabled: bool,
    state: RefCell<OverlayState>,
}

impl Default for FpsOverlay {
    fn default() -> Self {
        Self::new(false)
    }
}

impl FpsOverlay {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            state: RefCell::new(OverlayState::default()),
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.state.borrow_mut().prepared = None;
        }
    }

    pub fn toggle(&mut self) -> bool {
        let next = !self.enabled;
        self.set_enabled(next);
        next
    }

    /// Record frame timing and draw the corner readout when enabled.
    /// When disabled, clears any cached GPU overlay and emits zero draws.
    pub fn draw(
        &self,
        assets: &SettingsAssets,
        renderer: &Renderer,
        target: &FrameTarget,
    ) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        state.counter.record_frame(Instant::now());
        if !self.enabled {
            state.prepared = None;
            return Ok(());
        }
        let text = state.counter.formatted_readout().to_owned();
        if state
            .prepared
            .as_ref()
            .is_none_or(|(cached, _)| cached != &text)
        {
            let surfaces = build_surfaces(&assets.overlay_fonts(), &text)?;
            let scene = assets.prepare_overlay(renderer, &surfaces)?;
            state.prepared = Some((text, scene));
        }
        if let Some((_, scene)) = state.prepared.as_ref() {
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

    #[test]
    fn default_overlay_is_disabled_and_placeholder_formatted() {
        let overlay = FpsOverlay::default();
        assert!(!overlay.enabled());
        let counter = FpsCounter::new();
        assert_eq!(counter.formatted_readout(), "--.- fps | --.- ms");
        assert!(counter.fps().is_none());
        assert!(counter.average_frame_time_ms().is_none());
    }

    #[test]
    fn toggle_switches_visibility_state() {
        let mut overlay = FpsOverlay::new(false);
        assert!(overlay.toggle());
        assert!(overlay.enabled());
        assert!(!overlay.toggle());
        assert!(!overlay.enabled());
        overlay.set_enabled(true);
        assert!(overlay.enabled());
    }

    #[test]
    fn counter_computes_accurate_fps_and_frame_time_and_throttles_refresh() {
        let base = Instant::now();
        let mut counter = FpsCounter::new();
        let frame_60hz = Duration::from_secs_f64(1.0 / 60.0);
        // First valid sample publishes immediately.
        counter.record_delta(frame_60hz, base);
        assert_eq!(counter.formatted_readout(), "60.0 fps | 16.7 ms");
        assert!((counter.fps().unwrap() - 60.0).abs() < 0.05);
        assert!((counter.average_frame_time_ms().unwrap() - 16.666).abs() < 0.05);

        // Within REFRESH_INTERVAL, readout stays steady to avoid churn.
        let frame_30hz = Duration::from_secs_f64(1.0 / 30.0);
        counter.record_delta(frame_30hz, base + Duration::from_millis(50));
        assert_eq!(counter.formatted_readout(), "60.0 fps | 16.7 ms");

        // After filling the rolling window and crossing REFRESH_INTERVAL, readout
        // reflects the steady 30 Hz cadence.
        for i in 0..WINDOW_SAMPLES {
            counter.record_delta(
                frame_30hz,
                base + Duration::from_millis(300 + i as u64 * 33),
            );
        }
        counter.record_delta(frame_30hz, base + Duration::from_millis(2000));
        assert_eq!(counter.formatted_readout(), "30.0 fps | 33.3 ms");
    }

    #[test]
    fn counter_ignores_outlier_pauses_and_zero_deltas() {
        let base = Instant::now();
        let mut counter = FpsCounter::new();
        counter.record_delta(Duration::ZERO, base);
        counter.record_delta(Duration::from_secs(10), base + Duration::from_secs(10));
        assert!(counter.fps().is_none());
        assert_eq!(counter.formatted_readout(), "--.- fps | --.- ms");

        counter.record_delta(Duration::from_millis(20), base + Duration::from_secs(11));
        assert_eq!(counter.formatted_readout(), "50.0 fps | 20.0 ms");
        // A long window drag spike does not poison the rolling average.
        counter.record_delta(Duration::from_secs(5), base + Duration::from_secs(16));
        assert_eq!(counter.formatted_readout(), "50.0 fps | 20.0 ms");
    }

    #[test]
    fn build_surfaces_produces_translucent_corner_pill_within_screen() {
        let synthetic = SyntheticFonts::new();
        let fonts = synthetic.as_overlay_fonts();
        let surfaces = build_surfaces(&fonts, "60.0 fps | 16.6 ms").unwrap();
        assert!(!surfaces.is_empty());
        // Background surface has translucent quads (alpha < 255).
        assert!(!surfaces[0].vertices.is_empty());
        assert!(surfaces[0].alpha.iter().any(|&a| a > 0 && a < 255));
        // Text surface has glyph vertices.
        assert!(surfaces[1..].iter().any(|s| !s.vertices.is_empty()));
        // All vertices lie cleanly inside the 640x480 logical UI canvas.
        for surface in &surfaces {
            for v in &surface.vertices {
                assert!(v[0] >= 0. && v[0] <= 640., "x out of bounds: {}", v[0]);
                assert!(v[1] >= 0. && v[1] <= 480., "y out of bounds: {}", v[1]);
            }
        }
    }
}

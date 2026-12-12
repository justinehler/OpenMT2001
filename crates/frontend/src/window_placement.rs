//! Where the game window opens.
//!
//! Where the system can say which part of a monitor is usable (the Windows
//! work area, without the taskbar) the window is fitted into it and centred.
//! Everywhere else the window opens exactly as it always did (its wanted size,
//! where the system puts it) unless the wanted size is larger than the monitor,
//! when it is shrunk to fit. Nothing is guessed: no margins are invented.
//!
//! [`place_window`] is a pure decision (sizes in, size and position out) so it
//! is tested on every operating system. [`fit_window`] and
//! [`shrunk_to_monitor`] gather the inputs from winit and apply the result.

/// A rectangle in virtual-desktop pixels. `x` and `y` may be negative: a
/// monitor left of or above the primary one has negative coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    fn is_usable(&self) -> bool {
        self.width > 0 && self.height > 0
    }

    fn contains(&self, (x, y): (i32, i32)) -> bool {
        let (x, y) = (i64::from(x), i64::from(y));
        x >= i64::from(self.x)
            && y >= i64::from(self.y)
            && x < i64::from(self.x) + i64::from(self.width)
            && y < i64::from(self.y) + i64::from(self.height)
    }

    fn intersects(&self, other: Rect) -> bool {
        self.is_usable()
            && other.is_usable()
            && i64::from(self.x) < i64::from(other.x) + i64::from(other.width)
            && i64::from(other.x) < i64::from(self.x) + i64::from(self.width)
            && i64::from(self.y) < i64::from(other.y) + i64::from(other.height)
            && i64::from(other.y) < i64::from(self.y) + i64::from(self.height)
    }
}

/// The part of one monitor the game window may use and that monitor's pixel
/// scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Monitor {
    /// The usable area, in virtual-desktop pixels.
    pub work_area: Rect,
    /// True when `work_area` is the system's own answer (the area without the
    /// taskbar); false when it is just the whole monitor.
    pub work_area_known: bool,
    pub scale_factor: f64,
}

/// The inner (client) size the game would like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WantedSize {
    /// Scales with the monitor (the default window).
    Logical(u32, u32),
    /// Exactly this many pixels (a size the player asked for).
    Physical(u32, u32),
}

/// The default window: the game's own 4:3 picture.
pub const DEFAULT_WINDOW: WantedSize = WantedSize::Logical(960, 720);

/// A window squeezed to fit never gets smaller than this while it keeps its
/// aspect (it stops once it is this wide or this tall); a work area smaller
/// than this plus the frame is overrun on the right and bottom, with the top
/// left corner and title bar on screen.
pub const MIN_INNER_SIZE: (u32, u32) = (640, 480);

/// Where the game window goes: the inner size to request and the outer
/// (frame included) top-left position. The position is `None` when the system
/// picks it (no usable monitor, or no known work area).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub inner_size: (u32, u32),
    pub outer_position: Option<(i32, i32)>,
    /// The size differs from the wanted one (the wanted one did not fit).
    pub resized: bool,
}

/// Windowed geometry captured before entering borderless fullscreen so leaving
/// fullscreen puts the window back where the player left it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowedBounds {
    pub inner_size: (u32, u32),
    pub outer_position: Option<(i32, i32)>,
    pub maximized: bool,
}

/// How to restore a window leaving borderless fullscreen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreAction {
    Maximized,
    Bounds(Placement),
}

/// Chooses the window's size and position.
///
/// * `frame` is the pixel size the frame adds to the inner size (outer minus
///   inner).
/// * `monitors` lists the monitors, the one to prefer first. The window goes
///   on the monitor containing `anchor` (a point such as the window's current
///   centre) and otherwise on the first usable one.
///
/// A wanted size that fits the work area is kept. One that does not is
/// shrunk, keeping its aspect (so the default 4:3 picture stays 4:3), until it
/// and its frame fit. When the work area is known the result is centred in it
/// and never starts left of or above it; when it is not (the whole monitor is
/// all that is known) the position is left to the system.
pub fn place_window(
    wanted: WantedSize,
    frame: (u32, u32),
    monitors: &[Monitor],
    anchor: Option<(i32, i32)>,
) -> Placement {
    let usable = |m: &&Monitor| m.work_area.is_usable();
    let chosen = anchor
        .and_then(|point| {
            monitors
                .iter()
                .filter(usable)
                .find(|m| m.work_area.contains(point))
        })
        .or_else(|| monitors.iter().find(usable));
    let Some(monitor) = chosen else {
        let (width, height) = wanted_pixels(wanted, 1.);
        return Placement {
            inner_size: (width, height),
            outer_position: None,
            resized: false,
        };
    };

    let area = monitor.work_area;
    let (wanted_width, wanted_height) = wanted_pixels(wanted, monitor.scale_factor);
    let available_width = area.width.saturating_sub(frame.0);
    let available_height = area.height.saturating_sub(frame.1);
    let mut inner = (wanted_width, wanted_height);
    if wanted_width > available_width || wanted_height > available_height {
        inner = largest_within(inner, (available_width, available_height));
        let floor = (
            MIN_INNER_SIZE.0.min(wanted_width),
            MIN_INNER_SIZE.1.min(wanted_height),
        );
        if inner.0 < floor.0 && inner.1 < floor.1 {
            inner = smallest_beyond((wanted_width, wanted_height), floor);
        }
    }

    let outer_width = i64::from(inner.0) + i64::from(frame.0);
    let outer_height = i64::from(inner.1) + i64::from(frame.1);
    let centred = |origin: i32, extent: u32, outer: i64| {
        let spare = (i64::from(extent) - outer).max(0);
        i32::try_from(i64::from(origin) + spare / 2).unwrap_or(origin)
    };
    Placement {
        inner_size: inner,
        resized: inner != (wanted_width, wanted_height),
        outer_position: monitor.work_area_known.then_some((
            centred(area.x, area.width, outer_width),
            centred(area.y, area.height, outer_height),
        )),
    }
}

fn wanted_pixels(wanted: WantedSize, scale_factor: f64) -> (u32, u32) {
    match wanted {
        WantedSize::Physical(width, height) => (width.max(1), height.max(1)),
        WantedSize::Logical(width, height) => {
            let scale = if scale_factor.is_finite() && scale_factor > 0. {
                scale_factor
            } else {
                1.
            };
            scaled(width, height, scale)
        }
    }
}

/// The largest size with `wanted`'s aspect that fits inside `bound`.
fn largest_within(wanted: (u32, u32), bound: (u32, u32)) -> (u32, u32) {
    let (wanted_width, wanted_height) = (u64::from(wanted.0), u64::from(wanted.1));
    let (bound_width, bound_height) = (u64::from(bound.0), u64::from(bound.1));
    let (width, height) = if bound_width * wanted_height <= bound_height * wanted_width {
        (bound_width, bound_width * wanted_height / wanted_width)
    } else {
        (bound_height * wanted_width / wanted_height, bound_height)
    };
    (width.max(1) as u32, height.max(1) as u32)
}

/// The smallest size with `wanted`'s aspect that is at least `floor` wide or
/// at least `floor` tall.
fn smallest_beyond(wanted: (u32, u32), floor: (u32, u32)) -> (u32, u32) {
    let (wanted_width, wanted_height) = (u64::from(wanted.0), u64::from(wanted.1));
    let (floor_width, floor_height) = (u64::from(floor.0), u64::from(floor.1));
    let (width, height) = if floor_width * wanted_height <= floor_height * wanted_width {
        (
            floor_width,
            (floor_width * wanted_height).div_ceil(wanted_width),
        )
    } else {
        (
            (floor_height * wanted_width).div_ceil(wanted_height),
            floor_height,
        )
    };
    (width.max(1) as u32, height.max(1) as u32)
}

/// Chooses how to restore a window leaving borderless fullscreen.
///
/// * If the window was maximized before entering fullscreen, re-maximize it.
/// * If prior windowed bounds were captured and still overlap a usable monitor
///   (or no usable monitor is reported), restore them verbatim.
/// * If the saved position is now completely off-screen (for example, a
///   monitor was unplugged while fullscreen), fit the saved size onto an
///   available monitor instead of stranding the window off-screen.
/// * If no prior windowed bounds exist (the game started borderless), fall
///   back to [`place_window`] with `wanted`.
pub fn restore_window_decision(
    saved: Option<WindowedBounds>,
    wanted: WantedSize,
    frame: (u32, u32),
    monitors: &[Monitor],
    anchor: Option<(i32, i32)>,
) -> RestoreAction {
    if let Some(bounds) = saved {
        if bounds.maximized {
            return RestoreAction::Maximized;
        }
        if bounds.inner_size.0 > 0 && bounds.inner_size.1 > 0 {
            if let Some((x, y)) = bounds.outer_position {
                let saved_rect = Rect::new(
                    x,
                    y,
                    bounds.inner_size.0.saturating_add(frame.0),
                    bounds.inner_size.1.saturating_add(frame.1),
                );
                let mut usable = monitors
                    .iter()
                    .filter(|m| m.work_area.is_usable())
                    .peekable();
                let on_screen =
                    usable.peek().is_none() || usable.any(|m| m.work_area.intersects(saved_rect));
                if on_screen {
                    return RestoreAction::Bounds(Placement {
                        inner_size: bounds.inner_size,
                        outer_position: Some((x, y)),
                        resized: false,
                    });
                }
            }
            return RestoreAction::Bounds(place_window(
                WantedSize::Physical(bounds.inner_size.0, bounds.inner_size.1),
                frame,
                monitors,
                anchor,
            ));
        }
    }
    RestoreAction::Bounds(place_window(wanted, frame, monitors, anchor))
}

fn scaled(width: u32, height: u32, scale: f64) -> (u32, u32) {
    let apply = |value: u32| ((f64::from(value) * scale).round() as u32).max(1);
    (apply(width), apply(height))
}

#[cfg(feature = "native")]
pub use native::{capture_windowed_bounds, fit_window, restore_window, shrunk_to_monitor};

#[cfg(feature = "native")]
mod native {
    use super::{
        Monitor, Rect, RestoreAction, WantedSize, WindowedBounds, place_window,
        restore_window_decision,
    };
    use winit::{
        dpi::{PhysicalPosition, PhysicalSize},
        monitor::MonitorHandle,
        window::Window,
    };

    struct WindowContext {
        monitors: Vec<Monitor>,
        frame: (u32, u32),
        anchor: Option<(i32, i32)>,
    }

    fn window_context(window: &Window) -> WindowContext {
        let primary = window.primary_monitor();
        let mut handles: Vec<MonitorHandle> = window.available_monitors().collect();
        // The primary monitor first: it is where the window goes when nothing
        // says otherwise.
        handles.sort_by_key(|handle| Some(handle) != primary.as_ref());
        let monitors: Vec<Monitor> = handles.iter().map(monitor).collect();

        let outer = window.outer_size();
        let inner = window.inner_size();
        let frame = (
            outer.width.saturating_sub(inner.width),
            outer.height.saturating_sub(inner.height),
        );
        let anchor = window.outer_position().ok().map(|position| {
            (
                position.x.saturating_add((outer.width / 2) as i32),
                position.y.saturating_add((outer.height / 2) as i32),
            )
        });
        WindowContext {
            monitors,
            frame,
            anchor,
        }
    }

    /// Captures the window's current windowed size, position and maximized
    /// state before entering borderless fullscreen.
    pub fn capture_windowed_bounds(window: &Window) -> Option<WindowedBounds> {
        if window.fullscreen().is_some() {
            return None;
        }
        let maximized = window.is_maximized();
        let inner = window.inner_size();
        if !maximized && (inner.width == 0 || inner.height == 0) {
            return None;
        }
        Some(WindowedBounds {
            inner_size: (inner.width, inner.height),
            outer_position: window.outer_position().ok().map(|p| (p.x, p.y)),
            maximized,
        })
    }

    /// Sizes and moves a freshly created, still hidden window as
    /// [`place_window`] decides. Call it before showing the window.
    pub fn fit_window(window: &Window, wanted: WantedSize) {
        let context = window_context(window);

        let placement = place_window(wanted, context.frame, &context.monitors, context.anchor);
        eprintln!(
            "Window: {}x{} inside {} monitor(s), position {:?}",
            placement.inner_size.0,
            placement.inner_size.1,
            context.monitors.len(),
            placement.outer_position
        );
        let size = PhysicalSize::new(placement.inner_size.0, placement.inner_size.1);
        if let Some((x, y)) = placement.outer_position {
            window.set_outer_position(PhysicalPosition::new(x, y));
        }
        if placement.resized || placement.outer_position.is_some() {
            // Moving to a monitor with another scale can make the system resize
            // the window, so the size is requested after the move.
            let _ = window.request_inner_size(size);
        }
    }

    /// Restores the window's size and position after leaving borderless
    /// fullscreen, or fits it to the monitor when the game started borderless.
    pub fn restore_window(window: &Window, saved: Option<WindowedBounds>, wanted: WantedSize) {
        let context = window_context(window);
        match restore_window_decision(
            saved,
            wanted,
            context.frame,
            &context.monitors,
            context.anchor,
        ) {
            RestoreAction::Maximized => window.set_maximized(true),
            RestoreAction::Bounds(placement) => {
                window.set_maximized(false);
                if let Some((x, y)) = placement.outer_position {
                    window.set_outer_position(PhysicalPosition::new(x, y));
                }
                let _ = window.request_inner_size(PhysicalSize::new(
                    placement.inner_size.0,
                    placement.inner_size.1,
                ));
            }
        }
    }

    /// The size to create the window with when the wanted size is larger than
    /// `monitor`, `None` when it fits (the window is then made exactly as the
    /// wanted size says). For systems that cannot name a work area: the window
    /// is not moved and no margin is assumed.
    pub fn shrunk_to_monitor(wanted: WantedSize, monitor: &MonitorHandle) -> Option<(u32, u32)> {
        let placement = place_window(
            wanted,
            (0, 0),
            &[Monitor {
                work_area: whole(monitor),
                work_area_known: false,
                scale_factor: monitor.scale_factor(),
            }],
            None,
        );
        placement.resized.then_some(placement.inner_size)
    }

    fn whole(handle: &MonitorHandle) -> Rect {
        let position = handle.position();
        let size = handle.size();
        Rect::new(position.x, position.y, size.width, size.height)
    }

    fn monitor(handle: &MonitorHandle) -> Monitor {
        let full = whole(handle);
        let system = system_work_area(full);
        Monitor {
            work_area: system.unwrap_or(full),
            work_area_known: system.is_some(),
            scale_factor: handle.scale_factor(),
        }
    }

    /// The monitor's area without the taskbar, from the system.
    #[cfg(windows)]
    fn system_work_area(monitor: Rect) -> Option<Rect> {
        use windows_sys::Win32::{
            Foundation::POINT,
            Graphics::Gdi::{
                GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
            },
        };
        // SAFETY: plain Win32 queries with a correctly sized, initialised
        // MONITORINFO; nothing is retained.
        unsafe {
            let handle = MonitorFromPoint(
                POINT {
                    x: monitor.x,
                    y: monitor.y,
                },
                MONITOR_DEFAULTTONEAREST,
            );
            if handle.is_null() {
                return None;
            }
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(handle, &mut info) == 0 {
                return None;
            }
            let work = info.rcWork;
            let width = u32::try_from(work.right.checked_sub(work.left)?).ok()?;
            let height = u32::try_from(work.bottom.checked_sub(work.top)?).ok()?;
            Some(Rect::new(work.left, work.top, width, height)).filter(Rect::is_usable)
        }
    }

    #[cfg(not(windows))]
    fn system_work_area(_monitor: Rect) -> Option<Rect> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A typical Windows 11 frame around the client area: the invisible
    /// resize borders, the border and the title bar.
    const FRAME: (u32, u32) = (16, 39);

    fn screen(x: i32, y: i32, width: u32, height: u32, scale_factor: f64) -> Monitor {
        Monitor {
            work_area: Rect::new(x, y, width, height),
            work_area_known: true,
            scale_factor,
        }
    }

    /// A monitor whose work area the system cannot name (Linux, macOS): all
    /// that is known is the monitor itself.
    fn whole_monitor(x: i32, y: i32, width: u32, height: u32, scale_factor: f64) -> Monitor {
        Monitor {
            work_area_known: false,
            ..screen(x, y, width, height, scale_factor)
        }
    }

    fn fits(placement: &Placement, frame: (u32, u32), area: Rect) {
        let (x, y) = placement.outer_position.expect("a position");
        let right = i64::from(x) + i64::from(placement.inner_size.0) + i64::from(frame.0);
        let bottom = i64::from(y) + i64::from(placement.inner_size.1) + i64::from(frame.1);
        assert!(
            x >= area.x && y >= area.y,
            "{placement:?} starts off {area:?}"
        );
        assert!(
            right <= i64::from(area.x) + i64::from(area.width)
                && bottom <= i64::from(area.y) + i64::from(area.height),
            "{placement:?} runs off {area:?}"
        );
    }

    fn is_four_by_three(size: (u32, u32)) -> bool {
        (f64::from(size.0) / f64::from(size.1) - 4. / 3.).abs() < 0.01
    }

    #[test]
    fn a_1024_by_768_screen_with_a_taskbar_gets_a_smaller_4_3_window() {
        let area = Rect::new(0, 0, 1024, 728);
        let placement = place_window(
            DEFAULT_WINDOW,
            FRAME,
            &[Monitor {
                work_area: area,
                work_area_known: true,
                scale_factor: 1.,
            }],
            None,
        );
        assert!(placement.inner_size.0 < 960 && placement.inner_size.1 < 720);
        assert!(is_four_by_three(placement.inner_size), "{placement:?}");
        fits(&placement, FRAME, area);
        // Centred sideways and the largest window that fits tall ways.
        assert_eq!(placement.inner_size, (918, 689));
        assert_eq!(placement.outer_position, Some((45, 0)));
    }

    #[test]
    fn a_1366_by_768_screen_gets_the_largest_4_3_window_that_fits() {
        let area = Rect::new(0, 0, 1366, 728);
        let placement = place_window(DEFAULT_WINDOW, FRAME, &[screen(0, 0, 1366, 728, 1.)], None);
        assert_eq!(placement.inner_size, (918, 689));
        fits(&placement, FRAME, area);
        assert_eq!(placement.outer_position, Some((216, 0)));
    }

    #[test]
    fn a_1280_by_800_screen_with_a_40_px_taskbar_keeps_the_wanted_size() {
        let area = Rect::new(0, 0, 1280, 760);
        let placement = place_window(DEFAULT_WINDOW, FRAME, &[screen(0, 0, 1280, 760, 1.)], None);
        assert_eq!(placement.inner_size, (960, 720));
        fits(&placement, FRAME, area);
        // (1280 - 976) / 2 sideways; the 759 px window leaves 1 px spare.
        assert_eq!(placement.outer_position, Some((152, 0)));
    }

    #[test]
    fn a_4k_screen_at_200_percent_gets_the_scaled_default_window() {
        // 3840x2160 with an 80 px (physical) taskbar; the frame is physical
        // pixels too.
        let frame = (32, 78);
        let area = Rect::new(0, 0, 3840, 2080);
        let placement = place_window(DEFAULT_WINDOW, frame, &[screen(0, 0, 3840, 2080, 2.)], None);
        assert_eq!(placement.inner_size, (1920, 1440));
        fits(&placement, frame, area);
        assert_eq!(placement.outer_position, Some((944, 281)));
    }

    #[test]
    fn a_4k_screen_at_100_percent_keeps_a_small_window_in_the_middle() {
        let placement = place_window(DEFAULT_WINDOW, FRAME, &[screen(0, 0, 3840, 2080, 1.)], None);
        assert_eq!(placement.inner_size, (960, 720));
        assert_eq!(placement.outer_position, Some((1432, 660)));
    }

    #[test]
    fn a_150_percent_laptop_screen_scales_then_shrinks_to_fit() {
        // 1920x1080 at 150%: 1920x1040 usable pixels. 960x720 logical is
        // 1440x1080 physical: too tall, so it shrinks to the available height.
        let frame = (24, 58);
        let area = Rect::new(0, 0, 1920, 1040);
        let placement = place_window(
            DEFAULT_WINDOW,
            frame,
            &[screen(0, 0, 1920, 1040, 1.5)],
            None,
        );
        assert_eq!(placement.inner_size.1, 1040 - 58);
        assert!(is_four_by_three(placement.inner_size));
        fits(&placement, frame, area);
    }

    #[test]
    fn a_monitor_at_negative_coordinates_gets_a_window_inside_it() {
        let primary = screen(0, 0, 1920, 1040, 1.);
        let left = screen(-1280, -100, 1280, 984, 1.);
        let area = left.work_area;
        // The window opened on the left monitor, so it stays there.
        let placement = place_window(DEFAULT_WINDOW, FRAME, &[primary, left], Some((-600, 200)));
        fits(&placement, FRAME, area);
        let (x, y) = placement.outer_position.unwrap();
        assert!(x < 0, "left monitor means a negative x, got {x}");
        assert_eq!(placement.inner_size, (960, 720));
        assert_eq!(x, -1280 + (1280 - 976) / 2);
        assert_eq!(y, -100 + (984 - 759) / 2);

        // Without a position, or one that is on no monitor, the first
        // (primary) monitor is used.
        for anchor in [None, Some((9999, 9999))] {
            let placement = place_window(DEFAULT_WINDOW, FRAME, &[primary, left], anchor);
            assert!(placement.outer_position.unwrap().0 >= 0);
        }
    }

    #[test]
    fn a_small_monitor_above_the_primary_one_is_shrunk_to_fit() {
        let above = screen(300, -768, 1024, 728, 1.);
        let placement = place_window(
            DEFAULT_WINDOW,
            FRAME,
            &[screen(0, 0, 1920, 1040, 1.), above],
            Some((500, -300)),
        );
        fits(&placement, FRAME, above.work_area);
        assert!(placement.outer_position.unwrap().1 < 0);
    }

    #[test]
    fn a_work_area_smaller_than_the_minimum_keeps_the_minimum_at_the_top_left() {
        let area = Rect::new(-500, 20, 500, 400);
        let placement = place_window(
            DEFAULT_WINDOW,
            FRAME,
            &[Monitor {
                work_area: area,
                work_area_known: true,
                scale_factor: 1.,
            }],
            None,
        );
        assert_eq!(placement.inner_size, MIN_INNER_SIZE);
        // It cannot fit, so it starts at the corner instead of off-screen.
        assert_eq!(placement.outer_position, Some((-500, 20)));
    }

    #[test]
    fn a_wide_window_stops_shrinking_once_it_is_as_wide_as_the_minimum() {
        // 16:9 in a 500x300 work area: 640 wide is the floor, not 854.
        let placement = place_window(
            WantedSize::Physical(1920, 1080),
            FRAME,
            &[screen(0, 0, 500, 300, 1.)],
            None,
        );
        assert_eq!(placement.inner_size, (640, 360));
        assert_eq!(placement.outer_position, Some((0, 0)));
    }

    #[test]
    fn a_player_chosen_size_keeps_its_aspect_when_the_screen_is_smaller() {
        // 1920x1080 asked for, 1366x768 screen: 16:9 stays 16:9.
        let placement = place_window(
            WantedSize::Physical(1920, 1080),
            FRAME,
            &[screen(0, 0, 1366, 728, 1.)],
            None,
        );
        assert_eq!(placement.inner_size.1, 689);
        assert!(
            (f64::from(placement.inner_size.0) / f64::from(placement.inner_size.1) - 16. / 9.)
                .abs()
                < 0.01
        );
        fits(&placement, FRAME, Rect::new(0, 0, 1366, 728));
    }

    #[test]
    fn a_player_chosen_size_that_fits_is_kept_exactly_and_centred() {
        let placement = place_window(
            WantedSize::Physical(800, 600),
            FRAME,
            &[screen(0, 0, 1920, 1040, 2.)],
            None,
        );
        // Physical sizes do not follow the monitor's scale.
        assert_eq!(placement.inner_size, (800, 600));
        assert_eq!(placement.outer_position, Some((552, 200)));
    }

    #[test]
    fn no_usable_monitor_leaves_the_position_to_the_system() {
        for monitors in [
            &[][..],
            &[screen(0, 0, 0, 0, 1.)][..],
            &[screen(0, 0, 1024, 0, 1.)][..],
        ] {
            let placement = place_window(DEFAULT_WINDOW, FRAME, monitors, None);
            assert_eq!(placement.inner_size, (960, 720));
            assert_eq!(placement.outer_position, None);
        }
        // An unusable monitor in front is skipped.
        let placement = place_window(
            DEFAULT_WINDOW,
            FRAME,
            &[screen(0, 0, 0, 0, 1.), screen(0, 0, 1920, 1040, 1.)],
            None,
        );
        assert!(placement.outer_position.is_some());
    }

    #[test]
    fn nonsense_scale_factors_fall_back_to_one() {
        for scale in [0., -1., f64::NAN, f64::INFINITY] {
            let placement = place_window(
                DEFAULT_WINDOW,
                FRAME,
                &[screen(0, 0, 1920, 1040, scale)],
                None,
            );
            assert_eq!(placement.inner_size, (960, 720));
        }
    }

    #[test]
    fn the_window_never_starts_off_screen_on_any_screen_or_frame() {
        let sizes = [
            (640, 480),
            (800, 600),
            (1024, 728),
            (1024, 768),
            (1366, 728),
            (1920, 1040),
            (2560, 1400),
            (3840, 2080),
            (500, 300),
        ];
        let origins = [(0, 0), (-1920, 0), (1920, -200), (-3000, -1500)];
        for (width, height) in sizes {
            for (x, y) in origins {
                for scale in [1., 1.25, 1.5, 2.] {
                    for wanted in [DEFAULT_WINDOW, WantedSize::Physical(1920, 1080)] {
                        for frame in [(0, 0), FRAME, (32, 78)] {
                            let area = Rect::new(x, y, width, height);
                            let placement = place_window(
                                wanted,
                                frame,
                                &[Monitor {
                                    work_area: area,
                                    work_area_known: true,
                                    scale_factor: scale,
                                }],
                                None,
                            );
                            let (px, py) = placement.outer_position.unwrap();
                            assert!(px >= x && py >= y, "{area:?} {wanted:?} {placement:?}");
                            let must_fit = width > MIN_INNER_SIZE.0 + frame.0
                                && height > MIN_INNER_SIZE.1 + frame.1;
                            if must_fit {
                                fits(&placement, frame, area);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn without_a_known_work_area_a_window_that_fits_is_left_exactly_as_wanted() {
        // The same as before this module existed: the wanted size, the
        // system's position (no centring, no margins).
        for (width, height) in [
            (1024, 768),
            (1366, 768),
            (1280, 720),
            (1920, 1080),
            (960, 720),
        ] {
            let placement = place_window(
                DEFAULT_WINDOW,
                (0, 0),
                &[whole_monitor(0, 0, width, height, 1.)],
                None,
            );
            assert_eq!(placement.inner_size, (960, 720), "{width}x{height}");
            assert_eq!(placement.outer_position, None, "{width}x{height}");
            assert!(!placement.resized, "{width}x{height}");
        }
        // A scaled monitor: 960x720 logical at 200% is 1920x1440 pixels.
        let placement = place_window(
            DEFAULT_WINDOW,
            (0, 0),
            &[whole_monitor(0, 0, 3840, 2160, 2.)],
            None,
        );
        assert_eq!(placement.inner_size, (1920, 1440));
        assert!(!placement.resized && placement.outer_position.is_none());
        // A size the player asked for is kept too.
        let placement = place_window(
            WantedSize::Physical(1280, 720),
            (0, 0),
            &[whole_monitor(0, 0, 1366, 768, 1.)],
            None,
        );
        assert_eq!(placement.inner_size, (1280, 720));
        assert!(!placement.resized && placement.outer_position.is_none());
    }

    #[test]
    fn without_a_known_work_area_a_monitor_smaller_than_the_window_shrinks_it() {
        let placement = place_window(
            DEFAULT_WINDOW,
            (0, 0),
            &[whole_monitor(0, 0, 800, 600, 1.)],
            None,
        );
        assert_eq!(placement.inner_size, (800, 600));
        assert!(placement.resized);
        // Still not moved: the system places it.
        assert_eq!(placement.outer_position, None);

        let placement = place_window(
            DEFAULT_WINDOW,
            (0, 0),
            &[whole_monitor(0, 0, 1280, 600, 1.)],
            None,
        );
        assert_eq!(placement.inner_size, (800, 600));

        let placement = place_window(
            WantedSize::Physical(1920, 1080),
            (0, 0),
            &[whole_monitor(0, 0, 1366, 768, 1.)],
            None,
        );
        assert_eq!(placement.inner_size, (1365, 768));
        assert!(placement.resized);
    }

    #[test]
    fn a_known_work_area_reports_the_window_resized_only_when_it_shrank() {
        let kept = place_window(DEFAULT_WINDOW, FRAME, &[screen(0, 0, 1280, 760, 1.)], None);
        assert!(!kept.resized);
        let shrunk = place_window(DEFAULT_WINDOW, FRAME, &[screen(0, 0, 1024, 728, 1.)], None);
        assert!(shrunk.resized);
    }

    #[test]
    fn restore_window_keeps_saved_position_and_size_when_still_on_screen() {
        let primary = screen(0, 0, 1920, 1040, 1.);
        let saved = WindowedBounds {
            inner_size: (1024, 768),
            outer_position: Some((140, 90)),
            maximized: false,
        };
        assert_eq!(
            restore_window_decision(Some(saved), DEFAULT_WINDOW, FRAME, &[primary], None),
            RestoreAction::Bounds(Placement {
                inner_size: (1024, 768),
                outer_position: Some((140, 90)),
                resized: false,
            })
        );
        // Without any monitor geometry reported, trust the saved bounds.
        assert_eq!(
            restore_window_decision(Some(saved), DEFAULT_WINDOW, FRAME, &[], None),
            RestoreAction::Bounds(Placement {
                inner_size: (1024, 768),
                outer_position: Some((140, 90)),
                resized: false,
            })
        );
    }

    #[test]
    fn restore_window_recovers_when_saved_monitor_was_disconnected() {
        let primary = screen(0, 0, 1920, 1040, 1.);
        // Previously on a left monitor that is no longer attached.
        let saved = WindowedBounds {
            inner_size: (1024, 768),
            outer_position: Some((-1600, 120)),
            maximized: false,
        };
        let RestoreAction::Bounds(placement) =
            restore_window_decision(Some(saved), DEFAULT_WINDOW, FRAME, &[primary], None)
        else {
            panic!("expected placement fallback");
        };
        assert_eq!(placement.inner_size, (1024, 768));
        fits(&placement, FRAME, primary.work_area);
    }

    #[test]
    fn restore_window_preserves_maximized_and_wayland_and_startup_borderless() {
        let primary = screen(0, 0, 1920, 1040, 1.);
        let maximized = WindowedBounds {
            inner_size: (1920, 1040),
            outer_position: Some((0, 0)),
            maximized: true,
        };
        assert_eq!(
            restore_window_decision(Some(maximized), DEFAULT_WINDOW, FRAME, &[primary], None),
            RestoreAction::Maximized
        );
        // Wayland omits outer_position: keep the saved size and let the compositor place it.
        let wayland = WindowedBounds {
            inner_size: (1280, 720),
            outer_position: None,
            maximized: false,
        };
        let linux_monitor = whole_monitor(0, 0, 1920, 1080, 1.);
        assert_eq!(
            restore_window_decision(
                Some(wayland),
                DEFAULT_WINDOW,
                (0, 0),
                &[linux_monitor],
                None
            ),
            RestoreAction::Bounds(Placement {
                inner_size: (1280, 720),
                outer_position: None,
                resized: false,
            })
        );
        // Startup borderless (no saved bounds) or zero saved size falls back to wanted placement.
        for saved in [
            None,
            Some(WindowedBounds {
                inner_size: (0, 0),
                outer_position: Some((100, 100)),
                maximized: false,
            }),
        ] {
            assert_eq!(
                restore_window_decision(saved, DEFAULT_WINDOW, FRAME, &[primary], None),
                RestoreAction::Bounds(place_window(DEFAULT_WINDOW, FRAME, &[primary], None))
            );
        }
    }
}

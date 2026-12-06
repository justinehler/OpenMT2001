//! Where the game window opens: never larger than the screen's usable area,
//! never off-screen, centred.
//!
//! [`place_window`] is a pure decision (sizes in, size and position out) so it
//! is tested on every operating system. [`fit_window`] gathers the inputs from
//! winit (plus the Windows taskbar-excluded work area) and applies the result.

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
}

/// The part of one monitor the game window may use (the area without the
/// taskbar, dock or menu bar) and that monitor's pixel scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Monitor {
    pub work_area: Rect,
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

/// The window frame (title bar and borders) to assume when the platform
/// cannot say yet, in logical pixels: width, height.
const FALLBACK_FRAME: (u32, u32) = (8, 36);

/// Where the game window goes: the inner size to request and the outer
/// (frame included) top-left position. `None` when no monitor was usable and
/// the system picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub inner_size: (u32, u32),
    pub outer_position: Option<(i32, i32)>,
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
/// and its frame fit. The result is centred in the work area and never starts
/// left of or above it.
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
        outer_position: Some((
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

fn scaled(width: u32, height: u32, scale: f64) -> (u32, u32) {
    let apply = |value: u32| ((f64::from(value) * scale).round() as u32).max(1);
    (apply(width), apply(height))
}

/// The frame to plan with: the measured one, or a typical title bar and
/// borders when the platform reported none (a window not yet shown).
pub fn effective_frame(measured: (u32, u32), scale_factor: f64) -> (u32, u32) {
    if measured != (0, 0) {
        return measured;
    }
    let scale = if scale_factor.is_finite() && scale_factor > 0. {
        scale_factor
    } else {
        1.
    };
    scaled(FALLBACK_FRAME.0, FALLBACK_FRAME.1, scale)
}

/// A monitor's usable area when the system cannot say where its taskbar, dock
/// or menu bar is: the monitor minus a margin that covers the common ones.
pub fn work_area_with_safe_margin(monitor: Rect, scale_factor: f64) -> Rect {
    let scale = if scale_factor.is_finite() && scale_factor > 0. {
        scale_factor
    } else {
        1.
    };
    let margin = |logical: f64| (logical * scale).round() as u32;
    let (left, right, top, bottom) = (margin(8.), margin(8.), margin(32.), margin(56.));
    let width = monitor.width.saturating_sub(left + right);
    let height = monitor.height.saturating_sub(top + bottom);
    if width == 0 || height == 0 {
        return monitor;
    }
    Rect::new(
        monitor.x.saturating_add(left as i32),
        monitor.y.saturating_add(top as i32),
        width,
        height,
    )
}

#[cfg(feature = "native")]
pub use native::fit_window;

#[cfg(feature = "native")]
mod native {
    use super::{Monitor, Rect, WantedSize, effective_frame, place_window};
    use winit::{
        dpi::{PhysicalPosition, PhysicalSize},
        monitor::MonitorHandle,
        window::Window,
    };

    /// Sizes and moves a freshly created, still hidden window as
    /// [`place_window`] decides. Call it before showing the window.
    pub fn fit_window(window: &Window, wanted: WantedSize) {
        let primary = window.primary_monitor();
        let mut handles: Vec<MonitorHandle> = window.available_monitors().collect();
        // The primary monitor first: it is where the window goes when nothing
        // says otherwise.
        handles.sort_by_key(|handle| Some(handle) != primary.as_ref());
        let monitors: Vec<Monitor> = handles.iter().map(monitor).collect();

        let outer = window.outer_size();
        let inner = window.inner_size();
        let frame = effective_frame(
            (
                outer.width.saturating_sub(inner.width),
                outer.height.saturating_sub(inner.height),
            ),
            window.scale_factor(),
        );
        let anchor = window.outer_position().ok().map(|position| {
            (
                position.x.saturating_add((outer.width / 2) as i32),
                position.y.saturating_add((outer.height / 2) as i32),
            )
        });

        let placement = place_window(wanted, frame, &monitors, anchor);
        eprintln!(
            "Window: {}x{} inside {} monitor(s), position {:?}",
            placement.inner_size.0,
            placement.inner_size.1,
            monitors.len(),
            placement.outer_position
        );
        let size = PhysicalSize::new(placement.inner_size.0, placement.inner_size.1);
        if let Some((x, y)) = placement.outer_position {
            window.set_outer_position(PhysicalPosition::new(x, y));
        }
        // Moving to a monitor with another scale can make the system resize
        // the window, so the size is requested after the move.
        let _ = window.request_inner_size(size);
    }

    fn monitor(handle: &MonitorHandle) -> Monitor {
        let position = handle.position();
        let size = handle.size();
        let full = Rect::new(position.x, position.y, size.width, size.height);
        let scale_factor = handle.scale_factor();
        Monitor {
            work_area: system_work_area(full)
                .unwrap_or_else(|| super::work_area_with_safe_margin(full, scale_factor)),
            scale_factor,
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
            scale_factor,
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
    fn an_unknown_frame_is_a_typical_title_bar_scaled_for_the_monitor() {
        assert_eq!(effective_frame((16, 39), 1.), (16, 39));
        assert_eq!(effective_frame((0, 0), 1.), (8, 36));
        assert_eq!(effective_frame((0, 0), 2.), (16, 72));
        assert_eq!(effective_frame((0, 0), f64::NAN), (8, 36));
        // A frame with only one side known is believed.
        assert_eq!(effective_frame((0, 31), 1.), (0, 31));
    }

    #[test]
    fn the_safe_margin_work_area_stays_inside_the_monitor() {
        let monitor = Rect::new(-1366, 0, 1366, 768);
        let area = work_area_with_safe_margin(monitor, 1.);
        assert_eq!(area, Rect::new(-1358, 32, 1350, 680));
        let doubled = work_area_with_safe_margin(Rect::new(0, 0, 3840, 2160), 2.);
        assert_eq!(doubled, Rect::new(16, 64, 3808, 1984));
        // A monitor too small for the margins is used whole.
        let tiny = Rect::new(0, 0, 60, 80);
        assert_eq!(work_area_with_safe_margin(tiny, 1.), tiny);
    }
}

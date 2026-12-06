//! Optional wall-clock profile of the logic tick, switched on by
//! `OPENMT2001_PROFILE_PACE`. Off, every entry point is one cached boolean
//! test. On, the simulation thread sums the time of each scheduler stage,
//! each blocking request to the interface thread and a few counters over
//! two-second windows and prints one `LOGICCOST` line per window.
use std::{
    collections::BTreeMap,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

static FORCED: AtomicBool = AtomicBool::new(false);

/// Switch the profile on without the environment variable (headless
/// `--profile-ticks`).
pub fn force_on() {
    FORCED.store(true, Ordering::Relaxed);
}

/// Whether the profile is on.
pub fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    FORCED.load(Ordering::Relaxed)
        || *ENABLED.get_or_init(|| std::env::var_os("OPENMT2001_PROFILE_PACE").is_some())
}

#[derive(Default)]
struct Window {
    started: Option<Instant>,
    /// name -> (calls, total time, longest call)
    spans: BTreeMap<String, (u64, Duration, Duration)>,
    counters: BTreeMap<&'static str, u64>,
    /// Last value seen in the window (clock hour, say).
    gauges: BTreeMap<&'static str, u64>,
}
static WINDOW: Mutex<Window> = Mutex::new(Window {
    started: None,
    spans: BTreeMap::new(),
    counters: BTreeMap::new(),
    gauges: BTreeMap::new(),
});

/// Time since construction is charged to `name` when dropped.
pub struct Span(Option<(Instant, String)>);

/// Start timing `name`; the name is built only when the profile is on.
pub fn span(name: impl FnOnce() -> String) -> Span {
    Span(enabled().then(|| (Instant::now(), name())))
}

impl Drop for Span {
    fn drop(&mut self) {
        if let Some((started, name)) = self.0.take() {
            record(name, started.elapsed());
        }
    }
}

/// Charge `elapsed` to `name`.
pub fn record(name: String, elapsed: Duration) {
    if let Ok(mut window) = WINDOW.lock() {
        let entry = window.spans.entry(name).or_default();
        entry.0 += 1;
        entry.1 += elapsed;
        entry.2 = entry.2.max(elapsed);
    }
}

/// Add `amount` to a named counter.
pub fn count(name: &'static str, amount: u64) {
    if !enabled() {
        return;
    }
    if let Ok(mut window) = WINDOW.lock() {
        *window.counters.entry(name).or_default() += amount;
    }
}

/// Remember the latest value of a named gauge for the current window.
pub fn gauge(name: &'static str, value: u64) {
    if !enabled() {
        return;
    }
    if let Ok(mut window) = WINDOW.lock() {
        window.gauges.insert(name, value);
    }
}

/// Print and reset the window once it is two seconds old. Call it from the
/// simulation thread after each logic batch.
pub fn report_if_due() {
    if !enabled() {
        return;
    }
    let Ok(mut window) = WINDOW.lock() else {
        return;
    };
    let started = *window.started.get_or_insert_with(Instant::now);
    let elapsed = started.elapsed();
    // A headless run is short and fast: report every half second there.
    let period = if FORCED.load(Ordering::Relaxed) {
        Duration::from_millis(500)
    } else {
        Duration::from_secs(2)
    };
    if elapsed < period {
        return;
    }
    let ticks = window.counters.get("ticks").copied().unwrap_or(0).max(1);
    let mut line = format!(
        "LOGICCOST window={:.2}s ticks={ticks}",
        elapsed.as_secs_f64()
    );
    for (name, value) in &window.counters {
        if *name != "ticks" {
            line.push_str(&format!(" {name}={value}"));
        }
    }
    for (name, value) in &window.gauges {
        line.push_str(&format!(" {name}={value}"));
    }
    // Per-tick milliseconds, then calls per tick and the longest call.
    for (name, (calls, total, longest)) in &window.spans {
        line.push_str(&format!(
            " [{name}] ms/tick={:.3} calls/tick={:.2} max_ms={:.2}",
            total.as_secs_f64() * 1000. / ticks as f64,
            *calls as f64 / ticks as f64,
            longest.as_secs_f64() * 1000.
        ));
    }
    eprintln!("{line}");
    *window = Window {
        started: Some(Instant::now()),
        ..Window::default()
    };
}

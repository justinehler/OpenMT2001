//! Named CPU timers inside one frame, for finding where the draw thread spends
//! its time. Off unless `OPENMT2001_PROFILE_PACE` is set; then each scope adds
//! its wall time to a per-thread table and `frame_end` prints the table every
//! few seconds as `SUBPHASE` lines. Scopes nest, so a parent's time includes
//! its children's; names use `/` to show the nesting.
//!
//! A frame that calls `mark_refresh` (a whole-city refresh arrived) is tallied
//! in a separate table from the ordinary frames, so the steady per-frame cost
//! and the periodic refresh cost are reported apart.
use std::{
    cell::RefCell,
    sync::OnceLock,
    time::{Duration, Instant},
};

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("OPENMT2001_PROFILE_PACE").is_some())
}

#[derive(Default, Clone)]
struct Row {
    name: &'static str,
    total: Duration,
    worst: Duration,
    calls: u32,
}
#[derive(Default)]
struct Class {
    rows: Vec<Row>,
    counts: Vec<(&'static str, u64)>,
    frames: u32,
    wall: Duration,
}
#[derive(Default)]
struct Table {
    /// The frame being timed.
    current: Class,
    refresh: bool,
    /// Ordinary frames, then frames that received a city refresh.
    classes: [Class; 2],
    since: Option<Instant>,
    frame_started: Option<Instant>,
}
thread_local! { static TABLE: RefCell<Table> = RefCell::new(Table::default()); }

/// Adds the time from creation to drop to the named row.
pub struct Scope {
    name: &'static str,
    started: Option<Instant>,
}

pub fn scope(name: &'static str) -> Scope {
    Scope {
        name,
        started: enabled().then(Instant::now),
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        let Some(started) = self.started else {
            return;
        };
        let elapsed = started.elapsed();
        TABLE.with(|table| {
            let mut table = table.borrow_mut();
            let rows = &mut table.current.rows;
            let index = match rows.iter().position(|row| row.name == self.name) {
                Some(index) => index,
                None => {
                    rows.push(Row {
                        name: self.name,
                        ..Row::default()
                    });
                    rows.len() - 1
                }
            };
            let row = &mut rows[index];
            row.total += elapsed;
            row.worst = row.worst.max(elapsed);
            row.calls += 1;
        });
    }
}

/// Adds `amount` to a named per-frame counter, such as the number of draws.
pub fn count(name: &'static str, amount: u64) {
    if !enabled() {
        return;
    }
    TABLE.with(|table| {
        let counts = &mut table.borrow_mut().current.counts;
        match counts.iter_mut().find(|(n, _)| *n == name) {
            Some((_, total)) => *total += amount,
            None => counts.push((name, amount)),
        }
    });
}

/// Tallies the current frame with the frames that received a city refresh.
pub fn mark_refresh() {
    if enabled() {
        TABLE.with(|table| table.borrow_mut().refresh = true);
    }
}

fn merge(into: &mut Class, from: &mut Class) {
    for row in from.rows.drain(..) {
        match into.rows.iter_mut().find(|r| r.name == row.name) {
            Some(r) => {
                r.total += row.total;
                r.worst = r.worst.max(row.worst);
                r.calls += row.calls;
            }
            None => into.rows.push(row),
        }
    }
    for (name, amount) in from.counts.drain(..) {
        match into.counts.iter_mut().find(|(n, _)| *n == name) {
            Some((_, total)) => *total += amount,
            None => into.counts.push((name, amount)),
        }
    }
}

fn report(label: &str, class: &mut Class) {
    if class.frames == 0 {
        return;
    }
    let frames = f64::from(class.frames);
    eprintln!(
        "SUBPHASE class={label} frames={} wall_ms/frame={:.3}",
        class.frames,
        class.wall.as_secs_f64() * 1000. / frames
    );
    let mut rows = std::mem::take(&mut class.rows);
    rows.sort_by(|a, b| a.name.cmp(b.name));
    for row in rows {
        eprintln!(
            "SUBPHASE {label} {:<44} ms/frame={:>8.3} calls/frame={:>6.2} worst_ms={:>8.2}",
            row.name,
            row.total.as_secs_f64() * 1000. / frames,
            f64::from(row.calls) / frames,
            row.worst.as_secs_f64() * 1000.,
        );
    }
    let mut counts = std::mem::take(&mut class.counts);
    counts.sort();
    for (name, total) in counts {
        eprintln!(
            "SUBPHASE {label} {:<44} per_frame={:>10.1}",
            name,
            total as f64 / frames
        );
    }
    class.frames = 0;
    class.wall = Duration::ZERO;
}

/// Counts one finished frame on this thread and prints and clears the tables
/// once a window of about `window` has passed.
pub fn frame_end(window: Duration) {
    if !enabled() {
        return;
    }
    TABLE.with(|table| {
        let mut table = table.borrow_mut();
        let now = Instant::now();
        let class = usize::from(std::mem::take(&mut table.refresh));
        let mut current = std::mem::take(&mut table.current);
        let wall = current
            .rows
            .iter()
            .find(|row| row.name == "draw/total")
            .map_or(Duration::ZERO, |row| row.total);
        merge(&mut table.classes[class], &mut current);
        table.classes[class].frames += 1;
        table.classes[class].wall += wall;
        table.frame_started = Some(now);
        let since = *table.since.get_or_insert(now);
        if now.duration_since(since) < window {
            return;
        }
        eprintln!(
            "SUBPHASE window secs={:.1}",
            now.duration_since(since).as_secs_f64()
        );
        let [steady, refresh] = &mut table.classes;
        report("steady", steady);
        report("refresh", refresh);
        table.since = Some(now);
    });
}

/// Whether the profile switch is on.
pub fn is_enabled() -> bool {
    enabled()
}

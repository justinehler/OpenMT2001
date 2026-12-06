//! Named CPU timers inside one frame, for finding where the draw thread spends
//! its time. Off unless `OPENMT2001_PROFILE_PACE` is set; then each scope adds
//! its wall time to a per-thread table and `report` prints the table every few
//! seconds as `SUBPHASE` lines. Scopes nest, so a parent's time includes its
//! children's; names use `/` to show the nesting.
use std::{
    cell::RefCell,
    sync::OnceLock,
    time::{Duration, Instant},
};

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("OPENMT2001_PROFILE_PACE").is_some())
}

#[derive(Default)]
struct Row {
    name: &'static str,
    total: Duration,
    worst: Duration,
    calls: u32,
}
#[derive(Default)]
struct Table {
    rows: Vec<Row>,
    counts: Vec<(&'static str, u64)>,
    frames: u32,
    since: Option<Instant>,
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
            let index = match table
                .rows
                .iter()
                .position(|row| std::ptr::eq(row.name, self.name) || row.name == self.name)
            {
                Some(index) => index,
                None => {
                    table.rows.push(Row {
                        name: self.name,
                        ..Row::default()
                    });
                    table.rows.len() - 1
                }
            };
            let row = &mut table.rows[index];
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
        let mut table = table.borrow_mut();
        match table.counts.iter_mut().find(|(n, _)| *n == name) {
            Some((_, total)) => *total += amount,
            None => table.counts.push((name, amount)),
        }
    });
}

/// Counts one finished frame on this thread and prints and clears the table
/// once a window of about `window` has passed.
pub fn frame_end(window: Duration) {
    if !enabled() {
        return;
    }
    TABLE.with(|table| {
        let mut table = table.borrow_mut();
        table.frames += 1;
        let now = Instant::now();
        let since = *table.since.get_or_insert(now);
        if now.duration_since(since) < window {
            return;
        }
        let frames = table.frames.max(1) as f64;
        let mut rows = std::mem::take(&mut table.rows);
        rows.sort_by(|a, b| a.name.cmp(b.name));
        eprintln!(
            "SUBPHASE window frames={} secs={:.1}",
            table.frames,
            now.duration_since(since).as_secs_f64()
        );
        for row in rows {
            eprintln!(
                "SUBPHASE {:<44} ms/frame={:>8.3} calls/frame={:>6.2} worst_ms={:>8.2}",
                row.name,
                row.total.as_secs_f64() * 1000. / frames,
                f64::from(row.calls) / frames,
                row.worst.as_secs_f64() * 1000.,
            );
        }
        let mut counts = std::mem::take(&mut table.counts);
        counts.sort();
        for (name, total) in counts {
            eprintln!(
                "SUBPHASE {:<44} per_frame={:>10.1}",
                name,
                total as f64 / frames
            );
        }
        table.frames = 0;
        table.since = Some(now);
    });
}

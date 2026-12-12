//! Notice when this worker did not run for long enough that the other players
//! have stopped waiting for it: a stopped or suspended process, for example.
//! Only this peer's own clocks are consulted, so no message can claim it.

use std::{
    cell::Cell,
    time::{Duration, Instant, SystemTime},
};

/// A successor waits this long for survivors, and a survivor longer still for
/// its successor. A shorter silence cannot have lost this peer its place.
pub(super) const STALL: Duration = Duration::from_secs(8);

/// Minimum worker pause recorded as a potential silence-limit stall. Normal
/// loop passes sleep 10 ms.
const MIN_RECORDED_STALL: Duration = Duration::from_millis(250);
/// Keep the largest recent stall for this long so a smaller follow-up hiccup
/// cannot overwrite a silence-length freeze before links finish closing.
const RECENT_STALL_RETENTION: Duration = Duration::from_secs(30);

/// How long this worker must stall before a subsequent link drop means the
/// other peers have already given up on it. Set a few seconds under the
/// transport's silence limit so keepalive jitter cannot hide a real stall.
pub(super) fn silence_threshold(limit: Duration) -> Duration {
    let margin = Duration::from_secs(5).min(limit / 4);
    limit.saturating_sub(margin)
}

#[derive(Clone, Copy)]
struct Pulse {
    last: Instant,
    // The monotonic clock does not count a suspended computer everywhere.
    wall: SystemTime,
    stalled: Option<Instant>,
    recent_stall: Option<(Instant, Duration)>,
}

thread_local! {
    static PULSE: Cell<Option<Pulse>> = const { Cell::new(None) };
}

/// Called on every pass of the worker loop and of each bounded wait inside it.
pub(super) fn beat() {
    let (now, wall) = (Instant::now(), SystemTime::now());
    PULSE.with(|pulse| {
        let (stalled, recent_stall) = match pulse.get() {
            Some(previous) => {
                let mono = now.duration_since(previous.last);
                let wall_gap = wall.duration_since(previous.wall).unwrap_or(Duration::ZERO);
                let gap = mono.max(wall_gap);
                let stalled = if gap >= STALL {
                    Some(now)
                } else {
                    previous.stalled
                };
                let recent_stall = if gap >= MIN_RECORDED_STALL {
                    match previous.recent_stall {
                        Some((prev_end, prev_gap))
                            if now.saturating_duration_since(prev_end) < RECENT_STALL_RETENTION
                                && prev_gap > gap =>
                        {
                            Some((prev_end, prev_gap))
                        }
                        _ => Some((now, gap)),
                    }
                } else {
                    previous.recent_stall
                };
                (stalled, recent_stall)
            }
            None => (None, None),
        };
        pulse.set(Some(Pulse {
            last: now,
            wall,
            stalled,
            recent_stall,
        }));
    });
}

/// Whether a stall on this thread ended less than `recent` before `start`, or
/// at any time since it.
pub(super) fn stalled_around(start: Instant, recent: Duration) -> bool {
    beat();
    PULSE.with(|pulse| {
        pulse
            .get()
            .and_then(|pulse| pulse.stalled)
            .is_some_and(|end| end + recent >= start)
    })
}

/// Whether this thread recently stalled for at least `threshold`, ending
/// within the last `recent`.
pub(super) fn stalled_for(threshold: Duration, recent: Duration) -> bool {
    beat();
    let now = Instant::now();
    PULSE.with(|pulse| {
        pulse
            .get()
            .and_then(|pulse| pulse.recent_stall)
            .is_some_and(|(end, gap)| {
                gap >= threshold && now.saturating_duration_since(end) <= recent
            })
    })
}

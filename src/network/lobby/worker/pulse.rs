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

#[derive(Clone, Copy)]
struct Pulse {
    last: Instant,
    // The monotonic clock does not count a suspended computer everywhere.
    wall: SystemTime,
    stalled: Option<Instant>,
}

thread_local! {
    static PULSE: Cell<Option<Pulse>> = const { Cell::new(None) };
}

/// Called on every pass of the worker loop and of each bounded wait inside it.
pub(super) fn beat() {
    let (now, wall) = (Instant::now(), SystemTime::now());
    PULSE.with(|pulse| {
        let stalled = pulse.get().and_then(|previous| {
            let silent = now.duration_since(previous.last) >= STALL
                || wall
                    .duration_since(previous.wall)
                    .is_ok_and(|gap| gap >= STALL);
            if silent { Some(now) } else { previous.stalled }
        });
        pulse.set(Some(Pulse {
            last: now,
            wall,
            stalled,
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

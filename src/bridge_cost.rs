//! With `OPENMT2001_PROFILE_PACE`, counts the camera/UI round trips between
//! the worker (which waits for each) and the draw thread (which answers them
//! once per frame) and prints one `BRIDGECOST` line every two seconds:
//! worker side, how many operations and how long the worker waited in total;
//! draw side, frames, operations answered and time spent in the answering pass.
use std::{
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

pub fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("OPENMT2001_PROFILE_PACE").is_some())
}

static WAIT_NANOS: AtomicU64 = AtomicU64::new(0);
static WAIT_MAX_NANOS: AtomicU64 = AtomicU64::new(0);
static OPS: AtomicU64 = AtomicU64::new(0);
static FRAMES: AtomicU64 = AtomicU64::new(0);
static ANSWERED: AtomicU64 = AtomicU64::new(0);
static PUMP_NANOS: AtomicU64 = AtomicU64::new(0);
static HOST_CALLS: AtomicU64 = AtomicU64::new(0);
static HOST_ELAPSED: AtomicU64 = AtomicU64::new(0);
static HOST_ELAPSED_MAX: AtomicU64 = AtomicU64::new(0);
static TICK: AtomicU64 = AtomicU64::new(0);
static TICK_AT_PRINT: AtomicU64 = AtomicU64::new(0);
static LAST_PRINT: Mutex<Option<Instant>> = Mutex::new(None);

/// One `Host::frame` call with `elapsed` milliseconds of owed time to dispatch
/// (the timer dispatch drops none of it).
pub fn host_frame(elapsed: i32) {
    let elapsed = u64::from(elapsed.max(0) as u32);
    HOST_CALLS.fetch_add(1, Relaxed);
    HOST_ELAPSED.fetch_add(elapsed, Relaxed);
    HOST_ELAPSED_MAX.fetch_max(elapsed, Relaxed);
}

/// The worker waited `waited` for one operation's acknowledgement.
pub fn worker_waited(waited: Duration, logic_tick: u32) {
    TICK.fetch_max(u64::from(logic_tick), Relaxed);
    let nanos = waited.as_nanos() as u64;
    WAIT_NANOS.fetch_add(nanos, Relaxed);
    WAIT_MAX_NANOS.fetch_max(nanos, Relaxed);
    OPS.fetch_add(1, Relaxed);
}

/// One draw frame's answering pass took `spent` and answered `answered`
/// operations. Prints the window when two seconds have passed.
pub fn pump_pass(spent: Duration, answered: usize) {
    FRAMES.fetch_add(1, Relaxed);
    ANSWERED.fetch_add(answered as u64, Relaxed);
    PUMP_NANOS.fetch_add(spent.as_nanos() as u64, Relaxed);
    let Ok(mut last) = LAST_PRINT.lock() else {
        return;
    };
    let started = *last.get_or_insert_with(Instant::now);
    if started.elapsed() < Duration::from_secs(2) {
        return;
    }
    let seconds = started.elapsed().as_secs_f64();
    let take = |counter: &AtomicU64| counter.swap(0, Relaxed);
    let (ops, wait, wait_max) = (take(&OPS), take(&WAIT_NANOS), take(&WAIT_MAX_NANOS));
    let (frames, answered, pump) = (take(&FRAMES), take(&ANSWERED), take(&PUMP_NANOS));
    let (calls, owed, owed_max) = (
        take(&HOST_CALLS),
        take(&HOST_ELAPSED),
        take(&HOST_ELAPSED_MAX),
    );
    let tick = TICK.load(Relaxed);
    let ticks = tick.saturating_sub(TICK_AT_PRINT.swap(tick, Relaxed));
    let ms = |nanos: u64, per: u64| nanos as f64 / 1e6 / per.max(1) as f64;
    eprintln!(
        "BRIDGECOST host.frame calls/s={:.1} owed_ms mean={:.1} max={owed_max} | logic_ticks/s={:.1} worker: ops/s={:.1} wait_ms_per_op={:.2} wait_ms_max={:.1} | draw: frames/s={:.1} answered_per_frame={:.2} pump_ms_per_frame={:.2}",
        calls as f64 / seconds,
        owed as f64 / calls.max(1) as f64,
        ticks as f64 / seconds,
        ops as f64 / seconds,
        ms(wait, ops),
        wait_max as f64 / 1e6,
        frames as f64 / seconds,
        answered as f64 / frames.max(1) as f64,
        ms(pump, frames),
    );
    *last = Some(Instant::now());
}

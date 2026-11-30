//! Process-wide, opt-in headless AI diagnostics. Never part of saved state.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

static OWNER: Mutex<()> = Mutex::new(());
static ENABLED: AtomicBool = AtomicBool::new(false);
static START: AtomicU32 = AtomicU32::new(0);
static END: AtomicU32 = AtomicU32::new(0);
static TICK: AtomicU32 = AtomicU32::new(0);

/// Keeps tracing enabled for one run. Dropping it also handles early errors.
pub struct TraceGuard {
    _owner: MutexGuard<'static, ()>,
}

/// Configure a local headless run after its initial clock has been restored.
/// Only one traced simulation may run in a process at a time.
pub fn enable(start: u32, end: u32, tick: u32) -> Result<TraceGuard, String> {
    if start > end {
        return Err("AI trace requires T0 <= T1".into());
    }
    let owner = OWNER
        .try_lock()
        .map_err(|_| "an AI trace is already active")?;
    START.store(start, Ordering::Relaxed);
    END.store(end, Ordering::Relaxed);
    TICK.store(tick, Ordering::Relaxed);
    ENABLED.store(true, Ordering::Relaxed);
    Ok(TraceGuard { _owner: owner })
}

impl Drop for TraceGuard {
    fn drop(&mut self) {
        ENABLED.store(false, Ordering::Relaxed);
    }
}

/// The scheduler publishes Total immediately after incrementing it.
#[inline]
pub(crate) fn set_tick(tick: u32) {
    TICK.store(tick, Ordering::Relaxed);
}

/// Disabled trace points do exactly one relaxed load, with no other work.
#[inline]
pub(crate) fn tick() -> Option<u32> {
    if !ENABLED.load(Ordering::Relaxed) {
        return None;
    }
    let tick = TICK.load(Ordering::Relaxed);
    (START.load(Ordering::Relaxed)..=END.load(Ordering::Relaxed))
        .contains(&tick)
        .then_some(tick)
}

/// Snapshot the controller gates at an AI step or strategy call.
pub(crate) fn player(event: &str, player: &crate::player_manager::Player) {
    let Some(tick) = tick() else {
        return;
    };
    let b = &player.bytes;
    let word = crate::player_manager::word;
    eprintln!(
        "AI t={tick} slot={} event={event} strategy={} deadline={} attempts={} attempts2={} disabled={} stopped={} paused={} target={} lcg={}",
        b[0x1bc],
        word(b, 0x240),
        u16::from_le_bytes(b[0xb4c..0xb4e].try_into().unwrap()),
        b[0x1e44],
        b[0x1e45],
        b[0x1400],
        b[0x1403],
        b[0x1df8],
        word(b, 0xc) as i32,
        word(b, 0x224)
    );
}

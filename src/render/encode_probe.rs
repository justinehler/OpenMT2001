//! Temporary encode diagnostics for #650; removed before the final change.
use std::cell::RefCell;
struct Probe {
    enabled: bool,
    cache: bool,
    frames: usize,
    sums: [f64; 11],
}
thread_local! {
    static PROBE: RefCell<Probe> = RefCell::new(Probe {
        enabled: std::env::var_os("OPENMT2001_PROFILE_PACE").is_some(),
        cache: false,
        frames: 0,
        sums: [0.; 11],
    });
}
pub fn add(index: usize, value: f64) {
    PROBE.with_borrow_mut(|probe| {
        if probe.enabled {
            probe.sums[index] += value;
        }
    });
}
pub fn cache_enabled() -> bool {
    PROBE.with_borrow(|probe| probe.cache)
}
pub fn frame(city: bool) {
    PROBE.with_borrow_mut(|probe| {
        if !probe.enabled {
            return;
        }
        probe.cache = std::path::Path::new("/var/tmp/openmt650-encode-cache").exists();
        if !city {
            probe.frames = 0;
            probe.sums = [0.; 11];
            return;
        }
        probe.frames += 1;
        if probe.frames == 120 {
            eprintln!(
                "ENCODEPROBE frames={} means={:?}",
                probe.frames,
                probe.sums.map(|v| v / probe.frames as f64)
            );
            probe.frames = 0;
            probe.sums = [0.; 11];
        }
    });
}

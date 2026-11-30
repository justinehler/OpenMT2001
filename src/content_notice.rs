//! Report optional-content degradation once per feature in this process.
use std::sync::atomic::{AtomicU32, Ordering};
#[derive(Clone, Copy)]
pub enum Feature {
    Maps,
    Scenarios,
    Labels,
    BoardLanguage,
    Era,
    ProcessStartup,
    PeopleModels,
    RoadModels,
    TransportModels,
}
static REPORTED: AtomicU32 = AtomicU32::new(0);
pub fn once(feature: Feature, message: &str) {
    let bit = 1 << feature as u32;
    if REPORTED.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
        eprintln!("Content notice: {message}");
    }
}

#[cfg(feature = "lua4")]
#[unsafe(no_mangle)]
pub extern "C" fn openmt_lua4_older_era_notice() {
    once(
        Feature::Era,
        "Older era callback: engine suppressed restoration prompt and sound.",
    );
}

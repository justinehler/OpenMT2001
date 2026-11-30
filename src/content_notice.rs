//! Route older-content compatibility notices to the active file-set report.
#[derive(Clone, Copy)]
pub enum Feature {
    Maps,
    Scenarios,
    Labels,
    BoardLanguage,
    Era,
    ProcessStartup,
}
pub fn once(feature: Feature, message: &str) {
    use crate::executable::notice::{Report, State};
    let name = match feature {
        Feature::Maps => "Optional maps",
        Feature::Scenarios => "Optional scenarios",
        Feature::Labels => "Labels",
        Feature::BoardLanguage => "Board labels",
        Feature::Era => "Era restoration prompts and sounds",
        Feature::ProcessStartup => "Process startup",
    };
    Report::current().record(
        name,
        message,
        State::Missing,
        "Check your game files or supply a patch.",
    );
}

#[cfg(feature = "lua4")]
#[unsafe(no_mangle)]
pub extern "C" fn openmt_lua4_older_era_notice() {
    once(
        Feature::Era,
        "Older era callback: engine suppressed restoration prompt and sound.",
    );
}

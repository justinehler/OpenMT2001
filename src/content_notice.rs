//! Route older-content compatibility notices to the active file-set report.
#[derive(Clone, Copy)]
pub enum Feature {
    Maps,
    Scenarios,
    Labels,
    BoardLanguage,
    Era,
    ProcessStartup,
    CharacterNames,
    PeopleModels,
    RoadModels,
    TransportModels,
    CameraPaths,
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
        Feature::CharacterNames => "Character names",
        Feature::PeopleModels => "People models",
        Feature::RoadModels => "Road models",
        Feature::TransportModels => "Transport models",
        Feature::CameraPaths => "Camera paths",
    };
    let dependency = match feature {
        Feature::ProcessStartup => {
            "Some game startup data is unavailable; startup features may be limited."
        }
        _ => message,
    };
    Report::current().record(
        name,
        dependency,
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

#[cfg(test)]
mod tests {
    #[test]
    fn process_startup_degrades_once_without_exposing_internal_diagnostics() {
        use crate::executable::notice::{Report, State};
        let report = Report::default();
        let _scope = report.enter();
        for diagnostic in [
            "internal loader diagnostic",
            "internal discovery diagnostic",
        ] {
            super::once(super::Feature::ProcessStartup, diagnostic);
        }
        let notices = report.notices();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].feature, "Process startup");
        assert_eq!(notices[0].state, State::Missing);
        assert!(notices[0].dependency.contains("game startup data"));
        assert!(!notices[0].remedy.is_empty());
        let mut json = Vec::new();
        report.write_json(&mut json).unwrap();
        let json = String::from_utf8(json).unwrap();
        assert!(json.contains("Process startup"));
        assert!(!json.contains("internal"));
    }
}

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
    let remedy = match feature {
        // The engine skips these deliberately; no file is missing.
        Feature::Era => "Nothing is wrong with your game files.",
        _ => "Check your game files or supply a patch.",
    };
    Report::current().record(name, dependency, State::Missing, remedy);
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
    fn deliberate_era_suppression_does_not_ask_for_a_patch() {
        use crate::executable::notice::Report;
        let report = Report::default();
        let _scope = report.enter();
        super::once(super::Feature::Era, "suppressed");
        super::once(super::Feature::Maps, "absent");
        let notices = report.notices();
        let remedy = |feature: &str| {
            notices
                .iter()
                .find(|n| n.feature == feature)
                .unwrap()
                .remedy
                .clone()
        };
        assert!(!remedy("Era restoration prompts and sounds").contains("patch"));
        assert!(remedy("Optional maps").contains("patch"));
    }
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

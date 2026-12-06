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
impl Feature {
    /// Every feature, so tests can check each one's wording.
    pub const ALL: [Feature; 11] = [
        Feature::Maps,
        Feature::Scenarios,
        Feature::Labels,
        Feature::BoardLanguage,
        Feature::Era,
        Feature::ProcessStartup,
        Feature::CharacterNames,
        Feature::PeopleModels,
        Feature::RoadModels,
        Feature::TransportModels,
        Feature::CameraPaths,
    ];
    /// The key the report files this feature under. Other code matches on it,
    /// so it stays stable; [`player_title`] is what a player reads.
    pub fn name(self) -> &'static str {
        match self {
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
        }
    }
    /// The one sentence a player sees. It says what is missing and what the
    /// game does about it, in plain words. The call site's own message is
    /// internal detail: it goes to the log, never to the screen.
    pub fn sentence(self) -> &'static str {
        match self {
            Feature::Maps => {
                "Some multiplayer maps are missing files, so the map list may be incomplete."
            }
            Feature::Scenarios => {
                "The Sandbox scenario is missing from your game files; the other scenarios still work."
            }
            Feature::Labels => {
                "Some on-screen text is missing from your language files, so placeholders are shown."
            }
            Feature::BoardLanguage => {
                "Some board names are missing from your language files, so placeholders are shown."
            }
            Feature::Era => {
                "Older game scripts ask for a prompt and sound that the game skips on purpose."
            }
            Feature::ProcessStartup => {
                "Some game startup data could not be read, so default values are used."
            }
            Feature::CharacterNames => {
                "Character names could not be read from your game files, so they show up blank."
            }
            Feature::PeopleModels => {
                "Some people could not be found in your game files, so they may not appear."
            }
            Feature::RoadModels => {
                "Some road pieces could not be found in your game files, so they may not appear."
            }
            Feature::TransportModels => {
                "Some vehicles could not be found in your game files, so they may not appear."
            }
            Feature::CameraPaths => {
                "The opening camera moves could not be read from your game files, so they are skipped."
            }
        }
    }
    /// What the player can do about it. Empty when nothing is wrong.
    pub fn remedy(self) -> &'static str {
        match self {
            // The engine skips these deliberately; no file is missing.
            Feature::Era => "Nothing is wrong with your game files.",
            _ => "Check your game files or supply a patch.",
        }
    }
    /// A deliberate engine choice that is only logged: no banner, and the
    /// machine-readable report keeps it as `Skipped`.
    fn state(self) -> crate::executable::notice::State {
        use crate::executable::notice::State;
        match self {
            Feature::Era => State::Skipped,
            _ => State::Missing,
        }
    }
}

/// The heading a player sees on a banner for a report row. Report keys are
/// stable names other code matches on; some of them read like internals.
pub fn player_title(feature: &str) -> &str {
    match feature {
        "Optional maps" => "Multiplayer maps",
        "Optional scenarios" => "Scenarios",
        "Labels" => "On-screen text",
        "Board labels" => "Board names",
        "Process startup" => "Game startup",
        "Character names" => "Character names",
        "People models" => "People",
        "Road models" => "Roads",
        "Transport models" => "Vehicles",
        "Camera paths" => "Opening camera",
        other => other,
    }
}

/// Record a compatibility event once per file set. `detail` is for the log
/// only; the screen shows [`Feature::sentence`].
pub fn once(feature: Feature, detail: &str) {
    use crate::executable::notice::Report;
    let name = feature.name();
    let changed =
        Report::current().record_new(name, feature.sentence(), feature.state(), feature.remedy());
    if changed {
        eprintln!("openmt2001: game files: {name}: {detail}");
    }
}

#[cfg(feature = "lua4")]
#[unsafe(no_mangle)]
pub extern "C" fn openmt_lua4_older_era_notice() {
    once(
        Feature::Era,
        "an older era script asked for a prompt or sound; skipped on purpose",
    );
}

#[cfg(test)]
mod tests {
    use super::{Feature, once, player_title};
    use crate::executable::notice::{Report, State};

    /// Words a player must never read: they name engine or file-format
    /// internals. A word matches itself and its plural.
    const FORBIDDEN: &[&str] = &[
        "callback",
        "layout",
        "row",
        "bank",
        "producer",
        "projection",
        "canonical",
        "identity",
        "validated",
        "schema",
        "binding",
        "namespace",
        "locator",
        "mesh",
        "loader",
        "initialized",
        "executable",
        "suffix",
        "selector",
        "offset",
        "checksum",
        "hash",
        "engine",
        "bypass",
        "suppressed",
        "restoration",
        "appearance",
        "neutral",
        "unrecognized",
        "supplied",
        "dependency",
        "fallback",
        "extent",
        "token",
        "payload",
        "archive",
        "diagnostic",
    ];

    fn forbidden_words(text: &str) -> Vec<String> {
        text.to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| {
                FORBIDDEN
                    .iter()
                    .any(|f| *word == *f || *word == format!("{f}s"))
            })
            .map(str::to_owned)
            .collect()
    }

    /// Adding a feature without listing it here stops compiling.
    fn listed(feature: Feature) -> bool {
        match feature {
            Feature::Maps
            | Feature::Scenarios
            | Feature::Labels
            | Feature::BoardLanguage
            | Feature::Era
            | Feature::ProcessStartup
            | Feature::CharacterNames
            | Feature::PeopleModels
            | Feature::RoadModels
            | Feature::TransportModels
            | Feature::CameraPaths => Feature::ALL.iter().any(|f| f.name() == feature.name()),
        }
    }

    #[test]
    fn every_feature_is_covered_by_the_wording_checks() {
        assert!(Feature::ALL.iter().all(|f| listed(*f)));
        let names: std::collections::HashSet<_> = Feature::ALL.iter().map(|f| f.name()).collect();
        assert_eq!(names.len(), Feature::ALL.len());
    }

    #[test]
    fn older_era_skip_is_logged_and_reported_but_raises_no_banner() {
        let report = Report::default();
        let _scope = report.enter();
        once(Feature::Era, "older script asked for a prompt");
        once(Feature::Era, "and again");
        assert!(report.notices().is_empty(), "{:?}", report.notices());
        let rows = report.snapshot();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].feature, "Era restoration prompts and sounds");
        assert_eq!(rows[0].state, State::Skipped);
        assert!(!rows[0].degraded());
        let mut json = Vec::new();
        report.write_json(&mut json).unwrap();
        let json = String::from_utf8(json).unwrap();
        assert!(json.contains("Era restoration prompts and sounds"));
        assert!(json.contains("Skipped"));
    }

    #[test]
    fn a_real_problem_still_raises_a_banner_next_to_the_era_skip() {
        let report = Report::default();
        let _scope = report.enter();
        once(Feature::Era, "skipped");
        once(Feature::Maps, "absent");
        let notices = report.notices();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].feature, "Optional maps");
        assert!(notices[0].remedy.contains("patch"));
        assert_eq!(report.snapshot().len(), 2);
    }

    #[test]
    fn banner_text_never_shows_engine_wording_or_the_call_sites_detail() {
        const JARGON_DETAIL: &str =
            "callback layout row bank producer projection canonical identity executable schema";
        for feature in Feature::ALL {
            let report = Report::default();
            let _scope = report.enter();
            once(feature, JARGON_DETAIL);
            for notice in report.notices() {
                for text in [
                    player_title(&notice.feature),
                    notice.dependency.as_str(),
                    notice.remedy.as_str(),
                ] {
                    assert!(
                        forbidden_words(text).is_empty(),
                        "{}: {text:?} has {:?}",
                        notice.feature,
                        forbidden_words(text)
                    );
                }
                assert!(!notice.dependency.is_empty() && !notice.remedy.is_empty());
                // The banner shows only the first 100 characters of a line.
                assert!(notice.dependency.len() <= 90, "{:?}", notice.dependency);
            }
        }
    }

    #[test]
    fn deliberate_era_suppression_does_not_ask_for_a_patch() {
        assert!(!Feature::Era.remedy().contains("patch"));
        assert!(Feature::Maps.remedy().contains("patch"));
    }
    #[test]
    fn process_startup_degrades_once_without_exposing_internal_diagnostics() {
        let report = Report::default();
        let _scope = report.enter();
        for diagnostic in [
            "internal loader diagnostic",
            "internal discovery diagnostic",
        ] {
            once(Feature::ProcessStartup, diagnostic);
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

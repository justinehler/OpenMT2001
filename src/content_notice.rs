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

/// A report row other than a [`Feature`] that is worded for the player. A banner
/// shows a row's own text only when it matches one of these exactly.
pub struct PlainRow {
    /// The report key the emitter files the row under.
    pub feature: &'static str,
    pub title: &'static str,
    pub sentence: &'static str,
    pub remedy: &'static str,
}
pub const BUSINESS_LABELS: &str =
    "Some business names are missing from your language files, so placeholders are shown.";
pub const COMMODITY_LABELS: &str =
    "Some goods names are missing from your language files, so placeholders are shown.";
pub const LABELS_REMEDY: &str = "Check your game program and language files, or supply a patch.";
pub const SOUND_EFFECTS: &str =
    "Some game sound effects could not be loaded, so they will be silent.";
pub const AUCTION_VOICES: &str =
    "The auction voice recordings could not be loaded, so auctions will be silent.";
pub const AMBIENT_LIGHTS: &str = "The flashing city lights could not be loaded, so they are off.";
pub const LANDING_LIGHTS: &str = "The airport landing lights could not be loaded, so they are off.";
pub const MOVIES_AND_MUSIC: &str =
    "FFmpeg, the movie and music decoder, is missing or blocked, so movies and music are skipped.";
pub const MOVIES_AND_MUSIC_REMEDY: &str =
    "Extract the download again; check that Windows or macOS security is not blocking it.";
pub const MUSIC_FILES_MISSING: &str =
    "Some game music files could not be found, so that music is skipped.";
pub const MUSIC_FILES_MISSING_REMEDY: &str = FILES_REMEDY;
const FILES_REMEDY: &str = "Check your game files or supply a patch.";
pub const PLAIN_ROWS: &[PlainRow] = &[
    PlainRow {
        feature: "Business labels",
        title: "Business names",
        sentence: BUSINESS_LABELS,
        remedy: LABELS_REMEDY,
    },
    PlainRow {
        feature: "Commodity labels",
        title: "Goods names",
        sentence: COMMODITY_LABELS,
        remedy: LABELS_REMEDY,
    },
    PlainRow {
        feature: "Gameplay sound effects",
        title: "Sound effects",
        sentence: SOUND_EFFECTS,
        remedy: FILES_REMEDY,
    },
    PlainRow {
        feature: "Auction voices",
        title: "Auction voices",
        sentence: AUCTION_VOICES,
        remedy: FILES_REMEDY,
    },
    PlainRow {
        feature: "Ambient lights",
        title: "City lights",
        sentence: AMBIENT_LIGHTS,
        remedy: FILES_REMEDY,
    },
    PlainRow {
        feature: "Landing lights",
        title: "Airport lights",
        sentence: LANDING_LIGHTS,
        remedy: FILES_REMEDY,
    },
    PlainRow {
        feature: "Music files missing",
        title: "Music files",
        sentence: MUSIC_FILES_MISSING,
        remedy: MUSIC_FILES_MISSING_REMEDY,
    },
    PlainRow {
        feature: "Movies or compressed music skipped",
        title: "Movies and music",
        sentence: MOVIES_AND_MUSIC,
        remedy: MOVIES_AND_MUSIC_REMEDY,
    },
];
/// What a banner says about any row the program found it could not use but has
/// no sentence of its own for (rows made from the game program's data tables).
/// Their own names and dependency lists are internal and go only to the report.
pub const GENERIC_TITLE: &str = "Game program";
pub const GENERIC_SENTENCE: &str =
    "Some data could not be read from your game program, so a few features may be limited.";
pub const GENERIC_REMEDY: &str = "Use an unmodified copy of the game, or supply a patch.";

/// The heading a player sees on a banner for a report row. Report keys are
/// stable names other code matches on; some of them read like internals.
fn player_title(feature: &str) -> &str {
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
        "Era restoration prompts and sounds" => "Older game scripts",
        other => other,
    }
}

/// The only thing a banner may show for a report row: its heading, sentence and
/// remedy. Text a row carries itself is shown only when it is exactly one of
/// the sentences written above for players; anything else (a table-derived
/// row, a future emitter, an internal name) becomes the generic game-program
/// notice, so raw engine wording cannot reach the screen.
pub fn player_notice(row: &crate::executable::notice::Capability) -> [String; 3] {
    let own = |title: &str, sentence: &str, remedy: &str| {
        [title.to_owned(), sentence.to_owned(), remedy.to_owned()]
    };
    if let Some(feature) = Feature::ALL
        .iter()
        .find(|f| f.name() == row.feature && f.sentence() == row.dependency)
    {
        return own(
            player_title(feature.name()),
            feature.sentence(),
            feature.remedy(),
        );
    }
    if let Some(plain) = PLAIN_ROWS
        .iter()
        .find(|p| p.feature == row.feature && p.sentence == row.dependency)
    {
        return own(plain.title, plain.sentence, plain.remedy);
    }
    own(GENERIC_TITLE, GENERIC_SENTENCE, GENERIC_REMEDY)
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
    use super::*;
    use crate::executable::notice::{Capability, Report, State};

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

    fn assert_plain(lines: &[String; 3]) {
        for text in lines {
            assert!(
                forbidden_words(text).is_empty(),
                "{text:?} has {:?}",
                forbidden_words(text)
            );
            // The banner shows only the first 100 characters of a line.
            assert!(!text.is_empty() && text.len() <= 100, "{text:?}");
        }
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
                assert_plain(&player_notice(&notice));
            }
        }
    }

    fn row(feature: &str, dependency: &str) -> Capability {
        Capability {
            feature: feature.into(),
            dependency: dependency.into(),
            state: State::Missing,
            remedy: "Check the executable schema.".into(),
        }
    }

    #[test]
    fn every_worded_row_is_plain_and_shown_as_written() {
        for feature in Feature::ALL {
            let shown = player_notice(&row(feature.name(), feature.sentence()));
            assert_plain(&shown);
            assert_eq!(shown[1], feature.sentence());
            assert_eq!(shown[2], feature.remedy());
        }
        let mut seen = std::collections::HashSet::new();
        for plain in PLAIN_ROWS {
            assert!(seen.insert(plain.feature), "{} listed twice", plain.feature);
            let shown = player_notice(&row(plain.feature, plain.sentence));
            assert_plain(&shown);
            assert_eq!(shown[0], plain.title);
            assert_eq!(shown[1], plain.sentence);
        }
        assert_plain(&[
            GENERIC_TITLE.into(),
            GENERIC_SENTENCE.into(),
            GENERIC_REMEDY.into(),
        ]);
    }

    /// Every other row the report can hold: made from the game program's
    /// tables (feature names, dependency lists, schema ids), or from an
    /// emitter nobody has worded. None of their own text may reach a banner.
    #[test]
    fn any_other_row_becomes_the_generic_notice_without_its_own_text() {
        let hostile = [
            ("Executable schema 17", "Executable schema 17"),
            (
                "Mouse picking",
                "residents.people_model_references: Unavailable(Missing)",
            ),
            (
                "Event card targeting",
                "0x4a3c10: Malformed, 0x4b1970: Ambiguous",
            ),
            ("AI group queries", "locator mesh projection"),
            // A worded feature carrying text nobody vetted.
            (
                "Business labels",
                "label ID outside the source language bank",
            ),
            (
                "Ambient lights",
                "Flashing-light art unavailable; ambient lights disabled.",
            ),
            (
                "Optional maps",
                "Map selector omits entries whose launch file is absent.",
            ),
            (
                "Labels",
                "An event-card label is unavailable in the supplied language bank",
            ),
        ];
        for (feature, dependency) in hostile {
            let shown = player_notice(&row(feature, dependency));
            assert_plain(&shown);
            assert_eq!(
                shown,
                [GENERIC_TITLE, GENERIC_SENTENCE, GENERIC_REMEDY].map(str::to_owned)
            );
            let all = shown.join(" ");
            assert!(!all.contains(feature) && !all.contains(dependency));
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

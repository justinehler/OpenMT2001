//! Which original release a supplied executable is, by whole-file identity.
//!
//! The identity labels provenance and tells notices what that release shipped.
//! It never selects game rules: every copy runs the same engine.

use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    V1_0,
    V1_2,
    V1_3,
    V1_4,
    /// Any other executable, such as a localized or patched build.
    Unrecognized,
}

const DIGESTS: [(&str, Release); 4] = [
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        Release::V1_0,
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        Release::V1_2,
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        Release::V1_3,
    ),
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        Release::V1_4,
    ),
];

impl Release {
    pub fn identify(executable: &[u8]) -> Self {
        Self::from_digest(&format!("{:x}", Sha256::digest(executable)))
    }

    /// `digest` is the lowercase hexadecimal SHA-256 of the whole file.
    pub fn from_digest(digest: &str) -> Self {
        DIGESTS
            .iter()
            .find(|(known, _)| *known == digest)
            .map_or(Self::Unrecognized, |(_, release)| *release)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::V1_0 => "1.0",
            Self::V1_2 => "1.2",
            Self::V1_3 => "1.3",
            Self::V1_4 => "1.4",
            Self::Unrecognized => "unrecognized",
        }
    }

    /// The release as the network wire carries it (one byte).
    pub fn wire_code(self) -> u8 {
        match self {
            Self::V1_0 => 0,
            Self::V1_2 => 1,
            Self::V1_3 => 2,
            Self::V1_4 => 3,
            Self::Unrecognized => 4,
        }
    }

    pub fn from_wire_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => Self::V1_0,
            1 => Self::V1_2,
            2 => Self::V1_3,
            3 => Self::V1_4,
            4 => Self::Unrecognized,
            _ => return None,
        })
    }

    /// Whether two players on these releases may share a network game. Two
    /// different known releases may not: their rules and data differ. A copy
    /// that is not recognized cannot be named, so it is not turned away here;
    /// the connected start still compares the whole game content.
    pub fn plays_with(self, other: Self) -> bool {
        self == other || self == Self::Unrecognized || other == Self::Unrecognized
    }

    /// The (major, minor) its welcome caption names. A release that is not
    /// recognized shows 1.4, the version the engine targets.
    pub fn caption_numbers(self) -> [i32; 2] {
        match self {
            Self::V1_0 => [1, 0],
            Self::V1_2 => [1, 2],
            Self::V1_3 => [1, 3],
            Self::V1_4 | Self::Unrecognized => [1, 4],
        }
    }

    /// Whether this release's saves carry the session option word (section
    /// 0x400000: Sandbox, custom-map and Skirmish flags). The 1.0 writer
    /// (0x4b6bb0) has no such section and its reader (0x4b6f90) has no case
    /// for it; 1.2 and later write and read it. An unrecognized executable is
    /// held to the newest standard.
    pub fn writes_session_option_word(self) -> bool {
        self != Self::V1_0
    }

    /// The Sandbox hub (level 400002) first shipped in 1.2. An unrecognized
    /// executable is held to the newest standard, so a gap is still reported.
    pub fn expects_sandbox(self) -> bool {
        self != Self::V1_0
    }

    /// The multiplayer map picker folder (`MAPS/Multiplayer`) first shipped in
    /// 1.4; 1.0, 1.2 and 1.3 launch the hub's own map. An unrecognized
    /// executable is held to the newest standard.
    pub fn expects_map_picker(self) -> bool {
        matches!(self, Self::V1_4 | Self::Unrecognized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_known_digest_names_its_release_and_others_are_unrecognized() {
        for (digest, release) in DIGESTS {
            assert_eq!(Release::from_digest(digest), release);
        }
        assert_eq!(Release::from_digest("00"), Release::Unrecognized);
        assert_eq!(Release::identify(&[0u8; 16]), Release::Unrecognized);
        assert_eq!(Release::V1_0.label(), "1.0");
        assert_eq!(Release::V1_4.label(), "1.4");
    }

    #[test]
    fn wire_codes_round_trip_and_only_different_known_releases_refuse_each_other() {
        use Release::*;
        let all = [V1_0, V1_2, V1_3, V1_4, Unrecognized];
        for release in all {
            assert_eq!(Release::from_wire_code(release.wire_code()), Some(release));
        }
        assert_eq!(Release::from_wire_code(5), None);
        for a in all {
            for b in all {
                let known = a != Unrecognized && b != Unrecognized;
                assert_eq!(a.plays_with(b), !known || a == b, "{a:?} {b:?}");
                assert_eq!(a.plays_with(b), b.plays_with(a));
            }
        }
    }

    #[test]
    fn caption_numbers_follow_the_release_and_default_to_the_newest() {
        use Release::*;
        assert_eq!(
            [V1_0, V1_2, V1_3, V1_4, Unrecognized].map(Release::caption_numbers),
            [[1, 0], [1, 2], [1, 3], [1, 4], [1, 4]]
        );
        for release in [V1_0, V1_2, V1_3, V1_4] {
            let [major, minor] = release.caption_numbers();
            assert_eq!(format!("{major}.{minor}"), release.label());
        }
    }

    #[test]
    #[ignore = "requires the supplied 1.4 executable"]
    fn supplied_executable_captions_its_label() {
        let exe = std::fs::read(crate::fixtures::path("EXE")).unwrap();
        let [major, minor] = Release::identify(&exe).caption_numbers();
        assert_eq!(format!("{major}.{minor}"), "1.4");
    }

    #[test]
    fn only_the_first_release_saves_without_the_session_option_word() {
        use Release::*;
        assert_eq!(
            [V1_0, V1_2, V1_3, V1_4, Unrecognized].map(Release::writes_session_option_word),
            [false, true, true, true, true]
        );
    }

    #[test]
    fn per_release_expectations_follow_what_each_release_shipped() {
        use Release::*;
        assert_eq!(
            [V1_0, V1_2, V1_3, V1_4, Unrecognized].map(Release::expects_sandbox),
            [false, true, true, true, true]
        );
        assert_eq!(
            [V1_0, V1_2, V1_3, V1_4, Unrecognized].map(Release::expects_map_picker),
            [false, false, false, true, true]
        );
    }
}

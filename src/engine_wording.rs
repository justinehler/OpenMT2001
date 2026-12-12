//! The engine's own wording for text that the player's files lack (lines held
//! only by the executable, or language rows absent from older language banks).
//!
//! The player's copy is always preferred. These lines are used when the item
//! cannot be read, so that its absence never fails loading and the player is
//! still told what happened. They are written from the purpose of each line,
//! not from the original wording, and are plain ASCII so that every language
//! alphabet can draw them.
use crate::executable::release::Release;
use crate::game_data::{
    ItemId,
    credits::CREDITS,
    front_end::{INCOMPATIBLE_SAVE_NOTICE, MISSING_LEVEL_NOTICE, Notice},
    interface::{DESCRIPTOR_CAPTIONS, MAP_TRANSFER_NOTICES, MapTransferNotices},
    notices::{MULTIPLAYER_WARNINGS, MultiplayerWarnings},
    panels::AUCTION_TIMER_LABELS,
    players::DEFAULT_NAME,
};

/// Whether the engine stands in for the whole of an absent item. Such an
/// absence changes only wording, so it raises no player notice.
pub fn covers(item: ItemId) -> bool {
    [
        CREDITS.id(),
        INCOMPATIBLE_SAVE_NOTICE.id(),
        MISSING_LEVEL_NOTICE.id(),
        DESCRIPTOR_CAPTIONS.id(),
        MAP_TRANSFER_NOTICES.id(),
        MULTIPLAYER_WARNINGS.id(),
        AUCTION_TIMER_LABELS.id(),
        DEFAULT_NAME.id(),
    ]
    .contains(&item)
}

/// The out-of-sync dialog: one line per compared field, in comparison order
/// (rounding, precision, people, traffic, buildings, businesses, players).
pub fn multiplayer_warnings() -> MultiplayerWarnings {
    MultiplayerWarnings {
        title: b"Games out of step".to_vec(),
        differences: [
            "Games differ: rounding mode.",
            "Games differ: precision.",
            "Games differ: people.",
            "Games differ: traffic.",
            "Games differ: buildings.",
            "Games differ: businesses.",
            "Games differ: players.",
        ]
        .map(|line| line.as_bytes().to_vec()),
        late_command: b"A player's action arrived too late.".to_vec(),
    }
}

/// Lines for sending a multiplayer map to a joining player.
pub fn map_transfer_notices() -> MapTransferNotices {
    MapTransferNotices {
        downloading: b"Downloading the host's map...".to_vec(),
        overwrite: b"Replace your copy of this map?".to_vec(),
        missing: b"The host does not have this map.".to_vec(),
        write_failed: b"The map could not be saved.".to_vec(),
    }
}

/// Title of the network notice for players whose game versions differ.
pub const VERSION_MISMATCH_TITLE: &str = "Different versions";

/// Title of the network notice when a server rejects a join for a wrong password.
pub const WRONG_PASSWORD_TITLE: &str = "Wrong password";

/// Title of the network notice when a reconnect or spectator join is refused.
pub const JOIN_REFUSED_TITLE: &str = "Could not join";

/// Told to the player hosting, when someone with another game version asks to
/// join. The host's lobby stays as it was.
pub fn version_mismatch_for_host(host: Release, guest: Release) -> String {
    format!(
        "This game is version {} and the player who wants to join has version {}. Everyone must have the same version.",
        host.label(),
        guest.label()
    )
}

/// Told to the player who tried to join a game of another version.
pub fn version_mismatch_for_guest(host: Release, guest: Release) -> String {
    format!(
        "The game you tried to join is version {} and yours is version {}. Everyone must have the same version.",
        host.label(),
        guest.label()
    )
}

/// Title of the notice for an address that could not be reached.
pub const UNREACHABLE_TITLE: &str = "Could not connect";

/// Why a direct address could not be reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreachable {
    /// Nothing answered before the time ran out (a firewall or router drops the
    /// connection, or the computer is off).
    NoAnswer,
    /// The computer answered that nothing listens on that port.
    Refused,
    /// The network has no way to reach that address.
    NoRoute,
    /// Something answered, but not as a game of this version.
    NotThisGame,
    Other,
}

/// Told to the player whose typed address could not be reached, after the
/// connection attempt gave up (`seconds` is how long it waited).
pub fn unreachable_notice(address: std::net::SocketAddr, why: Unreachable, seconds: u64) -> String {
    let (ip, port) = (address.ip(), address.port());
    let reason = match why {
        Unreachable::NoAnswer if seconds == 1 => "no answer within 1 second".into(),
        Unreachable::NoAnswer => format!("no answer within {seconds} seconds"),
        Unreachable::Refused => "that computer is not hosting a game on that port".into(),
        Unreachable::NoRoute => "there is no network route to that address".into(),
        Unreachable::NotThisGame => "something answered, but not a game of this version".into(),
        Unreachable::Other => "the connection failed".into(),
    };
    format!(
        "Could not reach {ip} on port {port}: {reason}. Check the address and that the host has started the game. A host behind a home router must forward port {port}."
    )
}

/// Safe ASCII display name for a peer in engine-authored connection notices.
fn peer_display_name(name: &[u8]) -> String {
    let who: String = name
        .iter()
        .map(|&b| {
            if b.is_ascii_graphic() || b == b' ' {
                char::from(b)
            } else {
                '?'
            }
        })
        .collect();
    if who.trim().is_empty() {
        "the other player".to_string()
    } else {
        who
    }
}

/// The banner shown while an admitted peer has gone unanswered for several
/// seconds (`limit_seconds` is when the transport drops the peer). Clears as
/// soon as the peer answers again; replaced by `silent_peer_lines` if it times
/// out.
pub fn waiting_for_peer_lines(name: &[u8], was_host: bool, limit_seconds: u64) -> [String; 3] {
    let who = peer_display_name(name);
    let first = format!("Waiting for {who} to answer.");
    let second = if was_host {
        "The host has not answered for several seconds.".into()
    } else {
        "Their computer has not answered for several seconds.".into()
    };
    let third =
        format!("The game will resume if they answer, or drop them after {limit_seconds} seconds.");
    [first, second, third]
}

/// The banner for a player whose game lost a peer that stopped answering
/// (`seconds` is the silence the game waited out). The game's own messages
/// say the player left; this says why, that the shared game is over for that
/// player, and what happens next. The original has no such notice: its
/// network layer drops a lost player as one who quit.
pub fn silent_peer_lines(name: &[u8], was_host: bool, seconds: u64) -> [String; 3] {
    let who = peer_display_name(name);
    let first = format!("The connection to {who} was lost: no answer for {seconds} seconds.");
    if was_host {
        [
            first,
            "The shared game has ended. The host is gone.".into(),
            "The game goes on for you on your own.".into(),
        ]
    } else {
        [
            first,
            format!("The shared game has ended for {who}, who has been removed."),
            "The game goes on for you without them.".into(),
        ]
    }
}

/// Title of the notice shown on the menu after this player's shared session
/// ended because they were dropped or stopped answering.
pub const SESSION_LOST_TITLE: &str = "Connection lost";

/// Told to the player who was dropped by the authority, woke after stalling
/// past the silence limit, or was replaced during host migration.
pub fn session_lost_notice(
    reason: crate::network::lobby::worker::SessionLost,
    seconds: u64,
) -> String {
    use crate::network::lobby::worker::SessionLost;
    match reason {
        SessionLost::Dropped => format!(
            "You were dropped from the shared game: the host had no answer for {seconds} seconds. The other players have moved on without you."
        ),
        SessionLost::Stalled => format!(
            "The shared game was lost: this computer stopped answering for about {seconds} seconds and the other players disconnected. The game did not continue alone."
        ),
        SessionLost::Replaced => {
            "The shared game was lost: this computer was not responding while the host was replaced. The other players have moved on without you."
                .into()
        }
    }
}

/// Told to every player when a connected game could not start because the
/// players' game content differs without the versions telling (a patched or
/// changed copy, a different map).
pub fn game_content_differs_notice() -> String {
    "The game could not start: the players' games are not the same. Everyone must have the same version and the same game files.".into()
}

/// Whether a failed connected start is the players' game content differing:
/// this player's own check, or a peer's report of its check.
pub fn is_content_mismatch(error: &str) -> bool {
    error.contains("digest mismatch") || error.contains("could not validate connected startup")
}

/// Load Game refusal for a save whose level is not installed; `%d` is the
/// level number.
pub fn missing_level_notice() -> Notice {
    Notice {
        title: b"Level not found".to_vec(),
        body: b"This save needs level %d, not found.".to_vec(),
    }
}

/// Load Game refusal for a save from a version that cannot be read.
pub fn incompatible_save_notice() -> Notice {
    Notice {
        title: b"Save too old".to_vec(),
        body: b"This save is from an older version.".to_vec(),
    }
}

/// Load Game refusal for a save file that cannot be read as a save at all
/// (cut short, overwritten, or damaged in its header). `save` is the saved
/// game's name. The player is told the file was left as it was.
pub fn damaged_save_notice(save: &str) -> Notice {
    Notice {
        title: b"Load failed".to_vec(),
        body: format!(
            "The saved game {save} did not open.\nThis save file is damaged or incomplete.\nThe save itself was left as it was.\nPick another save, or move this one\nout of the saves folder."
        )
        .into_bytes(),
    }
}

/// Load Game refusal for a save file the disk would not give up: `why` is a
/// few plain words from `user_files::why`.
pub fn unreadable_save_notice(save: &str, why: &str) -> Notice {
    Notice {
        title: b"Load failed".to_vec(),
        body: format!(
            "The saved game {save} did not open.\nThe file could not be read because\n{why}.\nThe save itself was left as it was.\nFix that, or pick another save."
        )
        .into_bytes(),
    }
}

/// Title of the Skirmish notice for a map that has gone from the game folder.
pub const SKIRMISH_MAP_GONE_TITLE: &str = "Map missing";

/// Skirmish Start with a map that has gone from the game folder since the
/// setup screen listed it. One notice line; `map` is the map's file name.
pub fn skirmish_map_gone_notice(map: &str) -> String {
    let map: String = map
        .chars()
        .map(|c| if c.is_ascii_graphic() { c } else { '?' })
        .take(40)
        .collect();
    format!(
        "The map {map} is no longer in the game folder. The map list has been updated: please pick another map."
    )
}

/// Load Game refusal for a save that could not be set up for a reason other
/// than its level or version, such as a game file that is missing. `save` is
/// the saved game's name and `problem` says in one line what went wrong. The
/// player is told the save is untouched and what to do next.
pub fn load_failed_notice(save: &str, problem: &str) -> Notice {
    Notice {
        title: b"Load failed".to_vec(),
        body: format!(
            "The saved game {save} did not open.\n{problem}\nThe save itself was left as it was.\nPick another save. If this keeps\nhappening, start OpenMT2001 with\n--setup to choose your files again."
        )
        .into_bytes(),
    }
}

/// Hover caption of a picked scene object, by descriptor kind. Other kinds
/// take their captions from the language bank.
pub fn descriptor_caption(kind: u16) -> Option<&'static [u8]> {
    Some(match kind {
        3 => b"Moving vehicle",
        5 => b"Subway stop",
        6 => b"Parking garage",
        12 => b"Player marker",
        _ => return None,
    })
}

/// Labels shown in place of the turn countdown: the usual one, then the one
/// for an auction that found no buyer.
pub const AUCTION_TIMER_LABELS_TEXT: [&[u8]; 2] = [b"Turn over", b"No buyer"];

/// Format of the front-end version label; takes the two version numbers.
pub const VERSION_LABEL: &[u8] = b"Rules %d.%d";

/// The copy's version label format, or the engine's when it could not be read.
pub fn version_label(supplied: &[u8]) -> &[u8] {
    if supplied.is_empty() {
        VERSION_LABEL
    } else {
        supplied
    }
}

/// Name of a player who was given none.
pub const DEFAULT_PLAYER_NAME: &[u8] = b"Unnamed player";

/// The copy's default player name, even an empty one, or the engine's.
pub fn default_player_name(supplied: Option<&[u8]>) -> &[u8] {
    supplied.unwrap_or(DEFAULT_PLAYER_NAME)
}

/// Stands in for the credit names, which are not carried by the engine.
pub const CREDITS_NOTE: [&str; 3] = [
    "The original credit names",
    "could not be read from",
    "your game files.",
];

/// Engine-written labels for canonical language rows absent from older banks
/// (1.0 lacks 23, 24, 1586, 1767-1769 and 2226-2240; 1.2 lacks 2231-2240).
/// The player's own row is always preferred when present.
pub const ROW_LABELS: &[(u32, &str)] = &[
    (23, "Demo"),
    (24, "This is a demo."),
    (1586, "Graphics options"),
    (1767, "You have won."),
    (1768, "You have lost."),
    (1769, "You have completed the game."),
    (2226, "Skirmish"),
    (2227, "Sandbox"),
    (2228, "New skirmish"),
    (2229, "Sandbox"),
    (2230, "No opponents and no goal. Build freely."),
    (2231, "No objective"),
    (
        2232,
        "The game has no win condition and runs until every player has quit.",
    ),
    (2233, "Could not join the session."),
    (2234, "Joining the session..."),
    (2235, "Join"),
    (2236, "Map"),
    (2237, "Choose a map"),
    (2238, "No modifier"),
    (2239, "Campaign"),
    (2240, "Your scenarios"),
];

/// Engine-written label for a canonical language row absent from an older bank.
pub fn label_for_row(id: u32) -> Option<&'static str> {
    ROW_LABELS
        .binary_search_by_key(&id, |&(row_id, _)| row_id)
        .ok()
        .map(|i| ROW_LABELS[i].1)
}

/// Engine limitation, rather than a notice copied from the original game.
pub fn unsupported_auction_save_notice() -> Notice {
    Notice {
        title: b"No mid-auction resume yet.".to_vec(),
        body: b"Pick a save from city play.".to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::executable::notice::Report;
    use crate::game_data::{
        Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder, interface::TEXT_LITERALS,
    };

    #[test]
    fn version_mismatch_sentences_name_both_versions_for_every_pair() {
        use Release::*;
        let known = [V1_0, V1_2, V1_3, V1_4];
        for host in known {
            for guest in known.into_iter().filter(|&guest| guest != host) {
                let (h, g) = (host.label(), guest.label());
                assert_eq!(
                    version_mismatch_for_host(host, guest),
                    format!(
                        "This game is version {h} and the player who wants to join has version {g}. Everyone must have the same version."
                    )
                );
                assert_eq!(
                    version_mismatch_for_guest(host, guest),
                    format!(
                        "The game you tried to join is version {h} and yours is version {g}. Everyone must have the same version."
                    )
                );
            }
        }
        assert_eq!(
            version_mismatch_for_host(V1_4, V1_3),
            "This game is version 1.4 and the player who wants to join has version 1.3. Everyone must have the same version."
        );
    }

    #[test]
    fn unreachable_notice_names_the_address_port_wait_and_the_router_hint() {
        let address: std::net::SocketAddr = "192.0.2.7:2310".parse().unwrap();
        assert_eq!(
            unreachable_notice(address, Unreachable::NoAnswer, 3),
            "Could not reach 192.0.2.7 on port 2310: no answer within 3 seconds. Check the address and that the host has started the game. A host behind a home router must forward port 2310."
        );
        for why in [
            Unreachable::Refused,
            Unreachable::NoRoute,
            Unreachable::NotThisGame,
            Unreachable::Other,
        ] {
            let text = unreachable_notice("192.0.2.7:4000".parse().unwrap(), why, 3);
            assert!(
                text.starts_with("Could not reach 192.0.2.7 on port 4000: "),
                "{text}"
            );
            assert!(text.ends_with("must forward port 4000."), "{text}");
            assert!(!text.contains("within"), "{text}");
        }
    }

    #[test]
    fn a_silent_peer_is_named_with_the_wait_and_what_happens_next() {
        let lines = silent_peer_lines(b"alpha", true, 60);
        assert_eq!(
            lines,
            [
                "The connection to alpha was lost: no answer for 60 seconds.",
                "The shared game has ended. The host is gone.",
                "The game goes on for you on your own."
            ]
        );
        let lines = silent_peer_lines(b"bravo", false, 60);
        assert!(
            lines[0].contains("bravo") && lines[1].contains("bravo"),
            "{lines:?}"
        );
        assert!(lines[2].contains("goes on"), "{lines:?}");
        assert!(silent_peer_lines(b"", false, 60)[0].contains("the other player"));
        assert!(silent_peer_lines(&[0x80, b'x'], true, 60)[0].contains("?x"));
    }

    #[test]
    fn waiting_for_peer_names_the_player_and_the_timeout() {
        let lines = waiting_for_peer_lines(b"alpha", true, 60);
        assert_eq!(
            lines,
            [
                "Waiting for alpha to answer.",
                "The host has not answered for several seconds.",
                "The game will resume if they answer, or drop them after 60 seconds.",
            ]
        );
        let lines = waiting_for_peer_lines(b"bravo", false, 60);
        assert!(lines[0].contains("bravo"), "{lines:?}");
        assert!(lines[1].contains("computer"), "{lines:?}");
        assert!(lines[2].contains("60 seconds"), "{lines:?}");
        assert!(waiting_for_peer_lines(b"", false, 60)[0].contains("the other player"));
        assert!(waiting_for_peer_lines(&[0x80, b'x'], true, 60)[0].contains("?x"));
    }

    #[test]
    fn every_lost_session_reason_has_a_plain_notice() {
        use crate::network::lobby::worker::SessionLost;
        let dropped = session_lost_notice(SessionLost::Dropped, 60);
        assert!(dropped.contains("dropped") && dropped.contains("60 seconds"));
        let stalled = session_lost_notice(SessionLost::Stalled, 60);
        assert!(stalled.contains("60 seconds") && stalled.contains("not continue alone"));
        let replaced = session_lost_notice(SessionLost::Replaced, 60);
        assert!(replaced.contains("host was replaced"));
        for text in [&dropped, &stalled, &replaced] {
            assert!(text.is_ascii() && !text.is_empty(), "{text}");
        }
    }

    fn absent<T: GameItem>(builder: &mut StoreBuilder, key: ItemKey<T>, feature: &'static str) {
        builder
            .declare(
                key,
                SourceId(0),
                0,
                vec![Requirement::Optional(feature)],
                vec![],
            )
            .unwrap();
        builder.unavailable(key, Absence::Missing).unwrap();
    }

    #[test]
    fn items_the_engine_words_raise_no_player_notice() {
        let report = Report::default();
        let mut builder = StoreBuilder::new(report.clone());
        absent(&mut builder, CREDITS, "credits");
        absent(&mut builder, INCOMPATIBLE_SAVE_NOTICE, "old save");
        absent(&mut builder, MISSING_LEVEL_NOTICE, "missing level");
        absent(&mut builder, DESCRIPTOR_CAPTIONS, "captions");
        absent(&mut builder, MAP_TRANSFER_NOTICES, "map transfer");
        absent(&mut builder, MULTIPLAYER_WARNINGS, "warnings");
        absent(&mut builder, AUCTION_TIMER_LABELS, "auction labels");
        absent(&mut builder, DEFAULT_NAME, "default name");
        let data = builder.finish().unwrap();
        assert!(report.notices().is_empty(), "{:?}", report.notices());
        // The absence is still on record, and consumers still see it.
        assert_eq!(report.snapshot().len(), 8);
        assert!(data.get(MAP_TRANSFER_NOTICES).is_err());
    }

    #[test]
    fn an_item_without_a_stand_in_still_raises_its_notice() {
        let report = Report::default();
        let mut builder = StoreBuilder::new(report.clone());
        absent(&mut builder, MAP_TRANSFER_NOTICES, "shared");
        absent(&mut builder, TEXT_LITERALS, "shared");
        builder.finish().unwrap();
        let notices = report.notices();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].feature, "shared");
    }

    #[test]
    fn supplied_label_and_name_win_over_the_engines() {
        assert_eq!(version_label(b"Authored %d"), b"Authored %d");
        assert_eq!(version_label(b""), VERSION_LABEL);
        assert_eq!(default_player_name(Some(b"Authored")), b"Authored");
        assert_eq!(default_player_name(Some(b"")), b"");
        assert_eq!(default_player_name(None), DEFAULT_PLAYER_NAME);
    }

    #[test]
    fn every_line_can_be_drawn_and_stored() {
        let warnings = multiplayer_warnings();
        let transfer = map_transfer_notices();
        let mut lines = vec![warnings.title, warnings.late_command];
        lines.extend(warnings.differences);
        lines.extend([
            transfer.downloading,
            transfer.overwrite,
            transfer.missing,
            transfer.write_failed,
        ]);
        for notice in [missing_level_notice(), incompatible_save_notice()] {
            lines.extend([notice.title, notice.body]);
        }
        for kind in [3, 5, 6, 12] {
            lines.push(descriptor_caption(kind).unwrap().to_vec());
        }
        lines.extend(AUCTION_TIMER_LABELS_TEXT.map(<[u8]>::to_vec));
        lines.extend([VERSION_LABEL.to_vec(), DEFAULT_PLAYER_NAME.to_vec()]);
        lines.extend(CREDITS_NOTE.map(|line| line.as_bytes().to_vec()));
        lines.extend(ROW_LABELS.iter().map(|&(_, text)| text.as_bytes().to_vec()));
        for line in &lines {
            assert!(!line.is_empty());
            assert!(line.iter().all(|byte| (32..127).contains(byte)));
        }
        // The player record holds a name of at most 31 bytes.
        assert!(DEFAULT_PLAYER_NAME.len() < 32);
        assert_eq!(descriptor_caption(9), None);
    }

    #[test]
    fn row_label_lookup_matches_sorted_table() {
        assert!(ROW_LABELS.windows(2).all(|w| w[0].0 < w[1].0));
        for &(id, expected) in ROW_LABELS {
            assert_eq!(label_for_row(id), Some(expected));
        }
        for unlisted in [0, 1, 22, 25, 1585, 1587, 1766, 1770, 2225, 2241, 9999] {
            assert_eq!(label_for_row(unlisted), None);
        }
    }
}

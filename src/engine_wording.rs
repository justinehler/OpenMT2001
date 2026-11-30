//! The engine's own wording for text that only the player's executable holds.
//!
//! The player's copy is always preferred. These lines are used when the item
//! cannot be read, so that its absence never fails loading and the player is
//! still told what happened. They are written from the purpose of each line,
//! not from the original wording, and are plain ASCII so that every language
//! alphabet can draw them.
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
        title: b"Peers have drifted".to_vec(),
        differences: [
            "Peers differ: FPU rounding.",
            "Peers differ: FPU width.",
            "Peers differ: townsfolk.",
            "Peers differ: cars.",
            "Peers differ: houses.",
            "Peers differ: firms.",
            "Peers differ: tycoons.",
        ]
        .map(|line| line.as_bytes().to_vec()),
        late_command: b"A peer's order missed its tick.".to_vec(),
    }
}

/// Lines for sending a multiplayer map to a joining player.
pub fn map_transfer_notices() -> MapTransferNotices {
    MapTransferNotices {
        downloading: b"Copying map: host to you".to_vec(),
        overwrite: b"Replace your copy of this map?".to_vec(),
        missing: b"Host lacks the chosen map.".to_vec(),
        write_failed: b"Disk refused the map copy.".to_vec(),
    }
}

/// Load Game refusal for a save whose level is not installed; `%d` is the
/// level number.
pub fn missing_level_notice() -> Notice {
    Notice {
        title: b"Saved level not found".to_vec(),
        body: b"Save wants level %d; not found.".to_vec(),
    }
}

/// Load Game refusal for a save from a version that cannot be read.
pub fn incompatible_save_notice() -> Notice {
    Notice {
        title: b"Outdated save".to_vec(),
        body: b"Older edition's save; unreadable.".to_vec(),
    }
}

/// Hover caption of a picked scene object, by descriptor kind. Other kinds
/// take their captions from the language bank.
pub fn descriptor_caption(kind: u16) -> Option<&'static [u8]> {
    Some(match kind {
        3 => b"Vehicle on the move",
        5 => b"Tube halt",
        6 => b"Car park below the street",
        12 => b"Owner's flag",
        _ => return None,
    })
}

/// Labels shown in place of the turn countdown: the usual one, then the one
/// for an auction that found no buyer.
pub const AUCTION_TIMER_LABELS_TEXT: [&[u8]; 2] = [b"Turn ended", b"No buyer"];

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
pub const DEFAULT_PLAYER_NAME: &[u8] = b"Nameless owner";

/// The copy's default player name, even an empty one, or the engine's.
pub fn default_player_name(supplied: Option<&[u8]>) -> &[u8] {
    supplied.unwrap_or(DEFAULT_PLAYER_NAME)
}

/// Stands in for the credit names, which are not carried by the engine.
pub const CREDITS_NOTE: [&str; 3] = [
    "Who made it? Your copy knows.",
    "Its credit list stayed unread,",
    "so no names show up here.",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::executable::notice::Report;
    use crate::game_data::{
        Absence, GameItem, ItemKey, Requirement, SourceId, StoreBuilder, interface::TEXT_LITERALS,
    };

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
        for line in &lines {
            assert!(!line.is_empty());
            assert!(line.iter().all(|byte| (32..127).contains(byte)));
        }
        // The player record holds a name of at most 31 bytes.
        assert!(DEFAULT_PLAYER_NAME.len() < 32);
        assert_eq!(descriptor_caption(9), None);
    }
}

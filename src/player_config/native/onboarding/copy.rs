//! Every word the setup window shows, in one place, so the wording can be
//! read and reviewed without opening any layout or drawing code. Short,
//! natural sentences; no jargon; nothing here is a file path or an error code.

pub(super) const WINDOW_TITLE: &str = "OpenMT2001 Setup";
pub(super) const HEADER: &str = "OpenMT2001";
pub(super) const SUBTITLE: &str = "Select your copy of Monopoly Tycoon to get started.";

pub(super) const CHOOSE_ISO: &str = "Choose ISO...";
pub(super) const CHOOSE_FOLDER: &str = "Choose Folder...";
pub(super) const DROP_HINT: &str = "or drop an ISO or folder here";
pub(super) const DROP_ACTIVE: &str = "Drop it here to use it";
pub(super) const NOTHING_CHOSEN: &str = "Choose your game disc image or installed game folder.";
pub(super) const FOUND_HERE: &str = "Found on this computer";

pub(super) const FOLDER_READY: &str = "Ready to play";
pub(super) const CHANGE: &str = "Change...";
/// Beside the language of a copy that holds several: each press moves to the
/// next one, in place.
pub(super) const CHANGE_LANGUAGE: &str = "Change language";
pub(super) const ADD_PATCH: &str = "Add patch...";
pub(super) const LOOKING_FOR_PATCH: &str = "Looking for a patch...";
pub(super) const SPACE_TOO_SMALL_HINT: &str = "Choose a folder on a disk with more room.";

pub(super) const FOOTER_NOTE: &str = "Your original files won't be changed.";
pub(super) const CANCEL: &str = "Cancel";
pub(super) const INSTALL: &str = "Install & Play";
pub(super) const PLAY: &str = "Play";

pub(super) const COPYING: &str = "Copying game files...";
pub(super) const WORKING_HINT: &str =
    "This can take a few minutes. You can keep using your computer.";

pub(super) const PICK_ISO_TITLE: &str = "Choose your Monopoly Tycoon disc image";
pub(super) const PICK_FOLDER_TITLE: &str =
    "Choose your installed game folder, or the folder of your disc";
pub(super) const PICK_PATCH_TITLE: &str = "Choose a Monopoly Tycoon patch (1.2, 1.3 or 1.4)";
pub(super) const PICK_DESTINATION_TITLE: &str = "Choose where to put the game files";

/// What the first line of a chosen source says while it is being read.
pub(super) fn checking(name: &str) -> String {
    format!("Checking {name}...")
}
/// Second line of a ready disc image or disc folder.
pub(super) fn disc_details(version: &str, language: &str, size: &str) -> String {
    join_parts(&[&version_label(version), language, size])
}
/// Second line of a ready installed game.
pub(super) fn installed_details(version: &str, language: &str) -> String {
    join_parts(&[&version_label(version), language, FOLDER_READY])
}
pub(super) fn version_label(version: &str) -> String {
    if version == "unrecognized" || version.is_empty() {
        "Unknown version".into()
    } else {
        format!("Version {version}")
    }
}
fn join_parts(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}
/// The checked row for a patch setup found beside the game.
pub(super) fn apply_patch(version: &str, file: &str) -> String {
    if version.is_empty() {
        format!("Apply detected patch ({file})")
    } else {
        format!("Apply detected {version} patch ({file})")
    }
}
/// The quiet line that offers a patch when none was found.
pub(super) const HAVE_PATCH: &str = "Have a 1.4 patch?";
pub(super) fn use_instead(name: &str) -> String {
    format!("Use {name} instead")
}
pub(super) fn install_to(place: &str) -> String {
    format!("Install to: {place}")
}
pub(super) fn free_space(free: &str) -> String {
    format!("{free} free")
}
pub(super) fn not_enough_space(needed: &str, free: &str) -> String {
    format!("Not enough room: about {needed} needed, {free} free.")
}
pub(super) fn progress_detail(percent: u32, done: &str, total: &str) -> String {
    format!("{percent}% \u{b7} {done} of {total}")
}
pub(super) fn patch_not_usable(name: &str, reason: &str) -> String {
    format!("{name} can't be used as a patch. {reason}")
}
pub(super) const PATCH_NEEDS_GAME: &str = "Choose your game first, then add the patch.";
pub(super) const PICKER_FAILED: &str =
    "The file chooser could not open. You can also drop your game onto this window.";
/// Where a drop cannot reach the window (native Wayland), so it is not offered.
pub(super) const PICKER_FAILED_NO_DROP: &str = "The file chooser could not open. Install zenity and open OpenMT2001 again, or run it from a terminal with --setup --source and the path to your game.";
/// A choice could not be passed to setup, so the form comes back.
pub(super) const SEND_FAILED: &str =
    "Setup could not take that choice. Your game is still selected: press the button to try again.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_skip_empty_parts_and_name_unknown_versions_plainly() {
        assert_eq!(
            disc_details("1.0", "English (US)", "97.0 MB"),
            "Version 1.0 \u{b7} English (US) \u{b7} 97.0 MB"
        );
        assert_eq!(
            installed_details("unrecognized", ""),
            "Unknown version \u{b7} Ready to play"
        );
    }

    #[test]
    fn patch_rows_read_naturally_with_and_without_a_known_version() {
        assert_eq!(
            apply_patch("1.4", "mtpatch1_4.exe"),
            "Apply detected 1.4 patch (mtpatch1_4.exe)"
        );
        assert_eq!(
            apply_patch("", "update.exe"),
            "Apply detected patch (update.exe)"
        );
    }

    #[test]
    fn no_word_in_the_window_is_stiff_or_alarming() {
        let all = [
            SUBTITLE,
            NOTHING_CHOSEN,
            FOOTER_NOTE,
            WORKING_HINT,
            PATCH_NEEDS_GAME,
            PICKER_FAILED,
            PICKER_FAILED_NO_DROP,
            SEND_FAILED,
            SPACE_TOO_SMALL_HINT,
        ];
        for text in all {
            let lower = text.to_ascii_lowercase();
            for banned in ["please", "warning", "fatal", "invalid", "error", "!"] {
                assert!(!lower.contains(banned), "{text:?} contains {banned:?}");
            }
        }
    }
}

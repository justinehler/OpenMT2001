//! Choose engine-owned storage and check it before copying anything large.
use super::{
    MessageButtons, MessageDialogResult,
    backend::{Backend, FileDialog, MessageDialog},
};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

use super::super::disc::display_size as size;
fn required_space(bytes: u64) -> u64 {
    // Leave room for allocation, metadata, and small concurrent engine writes.
    bytes.saturating_add((bytes / 20).max(64 * 1024 * 1024))
}
/// A folder that cannot be written, in plain words. The system's own error
/// text goes to the terminal, not to the dialog.
fn plain(error: &impl std::fmt::Display, action: &str) -> String {
    let raw = error.to_string();
    eprintln!("Setup cannot {action} here: {raw}");
    let lower = raw.to_ascii_lowercase();
    if lower.contains("permission denied") || lower.contains("read-only") {
        format!("You are not allowed to {action} here.")
    } else if lower.contains("no space") || lower.contains("quota") {
        "The disk is full.".into()
    } else {
        format!("Setup cannot {action} here.")
    }
}
pub(super) fn check(folder: &Path, bytes: u64) -> Result<u64, String> {
    crate::durable_write::source_paths::check(folder).map_err(|e| e.to_string())?;
    let ancestor = super::super::disc::existing_ancestor(folder).map_err(|e| e.to_string())?;
    let available = super::super::disc::available_space(&ancestor).map_err(|e| e.to_string())?;
    let required = required_space(bytes);
    if available < required {
        return Err(format!(
            "This disk has {} free; setup needs about {}, including extra working space.",
            size(available),
            size(required)
        ));
    }
    crate::durable_write::create_directories(folder).map_err(|e| plain(&e, "create a folder"))?;
    let mut probe = tempfile::Builder::new()
        .prefix(".openmt-setup-check-")
        .tempfile_in(folder)
        .map_err(|e| plain(&e, "save files"))?;
    probe
        .write_all(b"storage check")
        .and_then(|()| probe.as_file().sync_all())
        .map_err(|e| plain(&e, "save files"))?;
    Ok(available)
}
/// The one question that asks where the copy goes and whether to start it:
/// what will be copied comes from the caller, the disk numbers from here.
pub(super) struct Offer<'a> {
    /// What setup will do, given the folder that is currently selected.
    pub describe: &'a dyn Fn(&Path) -> String,
    /// The button that starts the copy.
    pub accept: &'a str,
}
pub(super) fn offer(
    backend: &mut impl Backend,
    selected: &mut Option<PathBuf>,
    default: &Path,
    bytes: u64,
    offer: &Offer,
) -> Option<PathBuf> {
    offer_with(backend, selected, default, bytes, offer, check)
}
/// Storage alone, for a copy that setup confirms elsewhere.
pub(super) fn choose(
    backend: &mut impl Backend,
    selected: &mut Option<PathBuf>,
    default: &Path,
    bytes: u64,
) -> Option<PathBuf> {
    choose_with(backend, selected, default, bytes, check)
}
fn choose_with(
    backend: &mut impl Backend,
    selected: &mut Option<PathBuf>,
    default: &Path,
    bytes: u64,
    inspect: impl FnMut(&Path, u64) -> Result<u64, String>,
) -> Option<PathBuf> {
    let describe = |folder: &Path| {
        format!(
            "Setup will copy the game files into a new folder in:\n{}",
            super::super::setup_report::compact_path(folder)
        )
    };
    let offer = Offer {
        describe: &describe,
        accept: "Use this folder",
    };
    offer_with(backend, selected, default, bytes, &offer, inspect)
}
fn offer_with(
    backend: &mut impl Backend,
    selected: &mut Option<PathBuf>,
    default: &Path,
    bytes: u64,
    offer: &Offer,
    mut inspect: impl FnMut(&Path, u64) -> Result<u64, String>,
) -> Option<PathBuf> {
    let mut folder = selected.clone().unwrap_or_else(|| default.into());
    loop {
        let status = inspect(&folder, bytes);
        let description = match &status {
            Ok(available) => format!(
                "{}\n\nAbout {} needed, {} free.",
                (offer.describe)(&folder),
                size(required_space(bytes)),
                size(*available)
            ),
            Err(error) => format!(
                "This folder cannot be used:\n{}\n\n{error}\n\nChoose another folder on a disk with enough free space, or try this folder again after fixing the problem.",
                super::super::setup_report::display_path(&folder)
            ),
        };
        let accept = if status.is_ok() {
            offer.accept
        } else {
            "Try this folder again"
        };
        match MessageDialog::new()
            .set_title("OpenMT2001 game storage")
            .set_description(description)
            .set_buttons(MessageButtons::YesNoCancelCustom(
                accept.into(),
                "Choose another folder".into(),
                "Cancel setup".into(),
            ))
            .show(backend)
        {
            MessageDialogResult::Custom(answer) if answer == offer.accept && status.is_ok() => {
                *selected = Some(folder.clone());
                return Some(folder);
            }
            MessageDialogResult::Custom(answer) if answer == "Try this folder again" => continue,
            MessageDialogResult::Custom(answer) if answer == "Choose another folder" => {
                if let Some(chosen) = FileDialog::new()
                    .set_title("Choose where OpenMT2001 should keep its game files")
                    .set_directory(&folder)
                    .pick_folder(backend)
                {
                    folder = chosen;
                }
            }
            _ => return None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::super::backend::tests::FakeBackend;
    use super::*;
    #[test]
    fn full_or_unwritable_default_can_be_changed_without_reselecting_game_files() {
        for problem in ["Disk is full", "Folder is read only"] {
            let mut backend = FakeBackend {
                replies: [MessageDialogResult::No, MessageDialogResult::Yes].into(),
                picks: [Some("/invented other disk".into())].into(),
                ..Default::default()
            };
            let mut selected = None;
            let found = choose_with(
                &mut backend,
                &mut selected,
                Path::new("/invented default"),
                100,
                |folder, _| {
                    if folder == Path::new("/invented default") {
                        Err(problem.into())
                    } else {
                        Ok(100_000_000)
                    }
                },
            );
            assert_eq!(found, Some("/invented other disk".into()));
            assert_eq!(selected, found);
            assert!(backend.messages[0].description.contains(problem));
            assert!(backend.messages[1].description.contains("MB"));
            assert_eq!(backend.pickers.len(), 1);
        }
    }
    #[test]
    fn cancelling_destination_picker_returns_to_storage_and_retains_the_choice() {
        let mut backend = FakeBackend {
            replies: [MessageDialogResult::No, MessageDialogResult::Yes].into(),
            picks: [None].into(),
            ..Default::default()
        };
        let mut selected = Some("/invented remembered disk".into());
        assert_eq!(
            choose_with(
                &mut backend,
                &mut selected,
                Path::new("/invented default"),
                0,
                |_, _| Ok(u64::MAX)
            ),
            Some("/invented remembered disk".into())
        );
        assert!(backend.messages[1].description.contains("remembered disk"));
    }
    #[test]
    fn cancelling_storage_keeps_the_previous_destination() {
        let mut backend = FakeBackend {
            replies: [MessageDialogResult::Cancel].into(),
            ..Default::default()
        };
        let mut selected = None;
        assert!(
            choose_with(
                &mut backend,
                &mut selected,
                Path::new("/invented default"),
                0,
                |_, _| Ok(u64::MAX)
            )
            .is_none()
        );
        assert!(selected.is_none());
    }
    #[test]
    fn storage_probe_cleans_up_and_rejects_a_file_as_a_directory() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("engine storage");
        check(&folder, 0).unwrap();
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        let file = temp.path().join("invented file");
        std::fs::write(&file, b"synthetic").unwrap();
        assert!(check(&file, 0).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), b"synthetic");
        assert!(required_space(100) > 100);
        assert_eq!(required_space(u64::MAX), u64::MAX);
    }
    /// A zenity question is 310 pixels wide (about 25 letters a line) and its
    /// buttons must stay on a 768 pixel screen with a title bar and a panel:
    /// measured 2026-12-06 with real zenity, the first wording gave 680 pixels
    /// (21 model lines for long paths 752), which fits a 768 pixel screen only
    /// without a title bar and a panel; this wording gives 534 and 571 pixels.
    /// The model counts a few more lines than zenity draws, so 16 is about 600.
    #[test]
    fn the_copy_question_stays_short_enough_for_a_768_pixel_screen_with_long_paths() {
        let segment = "a-directory-name-longer-than-sixty-characters-for-this-test-x";
        let long = PathBuf::from(format!("/home/a-player/{segment}/{segment}/{segment}"));
        let name = "A-DISC-IMAGE-FILE-NAME-OF-SOME-LENGTH.iso";
        for (what, folder) in [
            ("disc", long.clone()),
            (
                "disc",
                PathBuf::from("/home/p/.local/share/OpenMT2001/game-data"),
            ),
            ("patch", long),
        ] {
            let describe = |folder: &Path| {
                if what == "disc" {
                    format!(
                        "Setup will copy the game from {name} (429 files, about 96.9 MB) into a new folder in:\n{}\nYour original files stay unchanged.",
                        crate::player_config::setup_report::compact_path(folder)
                    )
                } else {
                    format!(
                        "Setup will make a separate patched copy of the game in a new folder in:\n{}\nYour game files and the patch stay unchanged.",
                        crate::player_config::setup_report::compact_path(folder)
                    )
                }
            };
            let mut backend = FakeBackend {
                replies: [MessageDialogResult::Cancel].into(),
                ..Default::default()
            };
            let offer = Offer {
                describe: &describe,
                accept: "Copy game files",
            };
            offer_with(
                &mut backend,
                &mut None,
                &folder,
                163_000_000,
                &offer,
                |_, _| Ok(97_000_000_000),
            );
            let text = &backend.messages[0].description;
            let lines = crate::player_config::setup_report::tests::wrapped_lines(text, 25);
            // Windows also appends "Yes: ... No: ... Cancel: ..." to the text.
            let limit = if cfg!(windows) { 20 } else { 16 };
            assert!(lines <= limit, "{what}: {lines} lines:\n{text}");
        }
    }
}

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
fn check(folder: &Path, bytes: u64) -> Result<u64, String> {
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
    mut inspect: impl FnMut(&Path, u64) -> Result<u64, String>,
) -> Option<PathBuf> {
    let mut folder = selected.clone().unwrap_or_else(|| default.into());
    loop {
        let status = inspect(&folder, bytes);
        let description = match &status {
            Ok(available) => format!(
                "Setup will copy the game files into a new folder here:\n{}\n\nAbout {} needed, including extra working space; {} free. Your original files stay unchanged. Choose another folder to use a different disk.",
                super::super::setup_report::compact_path(&folder),
                size(required_space(bytes)),
                size(*available)
            ),
            Err(error) => format!(
                "This folder cannot be used:\n{}\n\n{error}\n\nChoose another folder on a disk with enough free space, or try this folder again after fixing the problem.",
                super::super::setup_report::compact_path(&folder)
            ),
        };
        match MessageDialog::new()
            .set_title("OpenMT2001 game storage")
            .set_description(description)
            .set_buttons(MessageButtons::YesNoCancelCustom(
                if status.is_ok() {
                    "Use this folder"
                } else {
                    "Try this folder again"
                }
                .into(),
                "Choose another folder".into(),
                "Cancel setup".into(),
            ))
            .show(backend)
        {
            MessageDialogResult::Custom(answer)
                if answer == "Use this folder" && status.is_ok() =>
            {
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
}

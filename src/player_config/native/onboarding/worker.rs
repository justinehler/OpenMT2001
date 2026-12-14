//! The window never reads a disc, a cabinet or a disk itself. Every slow
//! question goes to a worker thread; the answer comes back as an event on the
//! window's own loop, so the window keeps drawing and answering the whole time.
use super::{
    inspect,
    model::{Event, Id, Pick, Rejection},
    protocol::{self, FromWindow},
};
use crate::player_config::native::{
    backend::{Backend as _, FileDialog, SystemBackend},
    start_folder,
};
use std::{
    io::Write as _,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::mpsc::{Sender, channel},
};
use winit::event_loop::EventLoopProxy;

pub(super) type SetupEvent = Event;

pub(super) enum Work {
    Inspect(Id, PathBuf),
    SearchPatch(Id, PathBuf, String),
    CheckPatch(Id, PathBuf),
    CheckSpace(PathBuf),
}

/// Writes one message to the setup process. `false` when the message could
/// not be put into words the other side reads, so nothing was sent.
pub(super) fn emit(message: &FromWindow) -> bool {
    // Tests run inside the test harness, whose output is not a setup process.
    if cfg!(test) {
        return true;
    }
    let Some(line) = protocol::encode(message) else {
        return false;
    };
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(line.as_bytes());
    let _ = out.flush();
    true
}

const UNREADABLE: &str =
    "Setup could not read that. Check that you can open it, then choose it again.";

fn answer(work: Work) -> Event {
    match work {
        Work::Inspect(id, path) => {
            let result = catch_unwind(AssertUnwindSafe(|| inspect::inspect_source(&path)))
                .unwrap_or_else(|_| {
                    Err((
                        Rejection {
                            message: UNREADABLE.into(),
                            alternative: None,
                        },
                        format!("Reading '{}' stopped unexpectedly", path.display()),
                    ))
                });
            Event::Inspected(
                id,
                result.map_err(|(rejection, technical)| {
                    emit(&FromWindow::Log { text: technical });
                    rejection
                }),
            )
        }
        Work::SearchPatch(id, source, version) => Event::PatchSearched(
            id,
            catch_unwind(AssertUnwindSafe(|| inspect::find_patch(&source, &version)))
                .unwrap_or(None),
        ),
        Work::CheckPatch(id, path) => Event::PatchChecked(
            id,
            catch_unwind(AssertUnwindSafe(|| inspect::check_patch(&path)))
                .unwrap_or_else(|_| Err("Setup could not read it.".into()))
                .map_err(|reason| {
                    super::copy::patch_not_usable(&super::display_name(&path), &reason)
                }),
        ),
        Work::CheckSpace(folder) => {
            let free =
                catch_unwind(AssertUnwindSafe(|| inspect::free_space(&folder))).unwrap_or(None);
            Event::Space(folder, free)
        }
    }
}

/// Starts the worker and the one-time search for an installed game. The
/// returned sender takes work; dropping it ends the worker.
pub(super) fn spawn(proxy: EventLoopProxy<SetupEvent>) -> std::io::Result<Sender<Work>> {
    let (sender, receiver) = channel::<Work>();
    let answers = proxy.clone();
    std::thread::Builder::new()
        .name("setup-window-worker".into())
        .spawn(move || {
            for work in receiver {
                if answers.send_event(answer(work)).is_err() {
                    break;
                }
            }
        })?;
    // The search of the whole machine can take a while on a slow share: it has
    // a thread of its own so a chosen file is never queued behind it.
    std::thread::Builder::new()
        .name("setup-window-search".into())
        .spawn(move || {
            let found = catch_unwind(inspect::find_installed).unwrap_or(None);
            let _ = proxy.send_event(Event::Found(found));
        })?;
    Ok(sender)
}

/// A system file or folder chooser. `Err` when the chooser itself failed.
pub(super) fn choose(pick: Pick, last: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let mut backend = SystemBackend::default();
    let mut dialog = FileDialog::new();
    if let Some(folder) = start_folder::default_start(last) {
        dialog = dialog.set_directory(folder);
    }
    let picked = match pick {
        Pick::Iso => dialog
            .set_title(super::copy::PICK_ISO_TITLE)
            .add_filter("Disc image", &crate::player_config::disc::IMAGE_EXTENSIONS)
            .pick_file(&mut backend),
        Pick::Folder => dialog
            .set_title(super::copy::PICK_FOLDER_TITLE)
            .pick_folder(&mut backend),
        Pick::Patch => dialog
            .set_title(super::copy::PICK_PATCH_TITLE)
            .add_filter("Patch file (.exe)", &["exe"])
            .pick_file(&mut backend),
        Pick::Destination => dialog
            .set_title(super::copy::PICK_DESTINATION_TITLE)
            .pick_folder(&mut backend),
    };
    match backend.take_failure() {
        Some(error) => Err(error),
        None => Ok(picked),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worker_answers_space_and_unreadable_picks_without_a_window() {
        let temp = tempfile::tempdir().unwrap();
        match answer(Work::CheckSpace(temp.path().to_owned())) {
            Event::Space(path, free) => {
                assert_eq!(path, temp.path());
                assert!(free.is_some());
            }
            other => panic!("{other:?}"),
        }
        match answer(Work::Inspect(7, temp.path().join("missing.iso"))) {
            Event::Inspected(7, Err(rejection)) => assert!(!rejection.message.is_empty()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_file_that_is_not_a_patch_is_named_in_the_reason() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("setup.exe");
        std::fs::write(&file, vec![0u8; 300_000]).unwrap();
        match answer(Work::CheckPatch(3, file)) {
            Event::PatchChecked(3, Err(reason)) => {
                assert!(
                    reason.starts_with("setup.exe can't be used as a patch."),
                    "{reason}"
                );
            }
            other => panic!("{other:?}"),
        }
    }
}

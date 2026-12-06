//! One midnight Autosave attempt, kept apart from the Session callback so the
//! recoverable/fatal split can be tested without a Session.
//!
//! A failed save (no profile, the camera cannot be captured, the encoder
//! refuses, the disk is full or read-only) becomes an `AutosaveStatus::Failed`
//! that the player sees, and the next midnight tries again. Only a dead camera
//! worker or an explicit retirement halts the session: those mean the live
//! owner is gone, not that one save failed.
use openmt2001::camera::bank::RawRecord;
use openmt2001::save_menu::{
    AutosaveFailure as Failure, AutosaveStatus as Status, PreparedAutosave,
    camera_source::{Reader, Snapshot},
};
use std::path::Path;

/// The session cannot continue after this autosave.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Halt {
    /// The camera generation was explicitly retired during the save.
    Retired,
    /// The camera worker or its protocol failed; not a save failure.
    Fatal(String),
}

/// Why the cameras could not be captured.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum CaptureError {
    /// This save fails, the game goes on.
    Failed(Failure),
    Halt(Halt),
}

/// The camera cut an autosave encodes.
pub(super) struct Captured<'a> {
    pub records: [RawRecord; 2],
    pub interface_mode: u32,
    /// Present when the cut came from the UI's camera source: the file is
    /// published while that source holds the snapshot's epoch.
    pub snapshot: Option<(&'a Reader, Snapshot)>,
}

/// Prepare the slot, capture, encode and publish once. `Ok` carries what the
/// player is told (saved or failed); `Err` is a halt of the session.
pub(super) fn attempt<'a>(
    profile_root: Option<&Path>,
    capture: impl FnOnce() -> Result<Captured<'a>, CaptureError>,
    encode: impl FnOnce([RawRecord; 2], u32) -> Result<Vec<u8>, String>,
) -> Result<Status, Halt> {
    let destination = profile_root.map(|root| root.join("saves/autosave.sav"));
    let result = (|| -> Result<std::path::PathBuf, CaptureError> {
        let root = profile_root.ok_or(CaptureError::Failed(Failure::MissingSelectedProfile))?;
        let prepared = PreparedAutosave::prepare(root)
            .map_err(|e| CaptureError::Failed(Failure::Storage(e)))?;
        let captured = capture()?;
        let bytes = encode(captured.records, captured.interface_mode)
            .map_err(|e| CaptureError::Failed(Failure::Encoding(e)))?;
        match captured.snapshot {
            Some((source, snapshot)) => prepared.publish_from_snapshot(bytes, source, &snapshot),
            None => prepared.publish(bytes),
        }
        .map_err(|e| CaptureError::Failed(Failure::Storage(e)))
    })();
    match result {
        Ok(path) => Ok(Status::Saved(path)),
        Err(CaptureError::Halt(halt)) => Err(halt),
        Err(CaptureError::Failed(error)) => Ok(Status::Failed { destination, error }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openmt2001::fixtures::ScratchDirectory;

    fn native(cash: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        for value in [0x2000u32, 16, 7, 12, cash, 3, u32::MAX, 0] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }
    fn captured<'a>() -> Result<Captured<'a>, CaptureError> {
        Ok(Captured {
            records: [[0; 196]; 2],
            interface_mode: 0,
            snapshot: None,
        })
    }
    fn slot(root: &Path) -> std::path::PathBuf {
        root.join("saves/autosave.sav")
    }

    /// A producer/coherence failure on one midnight is reported, the slot is
    /// untouched, and the next midnight saves.
    #[test]
    fn failed_capture_is_reported_and_the_next_autosave_is_written() {
        let scratch = ScratchDirectory::new("AUTOSAVE_FLOW_RETRY");
        let root = scratch.0.join("profile");
        let first = attempt(
            Some(&root),
            || {
                Err(CaptureError::Failed(Failure::UnsupportedState(
                    "Legacy camera raw kind disagrees with host mode; normalization refused".into(),
                )))
            },
            |_, _| unreachable!("a failed capture is never encoded"),
        )
        .expect("a failed capture is not a halt");
        assert!(
            matches!(&first, Status::Failed { error: Failure::UnsupportedState(e), .. }
                if e.contains("normalization refused")),
            "{first:?}"
        );
        assert!(!slot(&root).exists(), "a failed autosave leaves no slot");

        let second =
            attempt(Some(&root), captured, |_, _| Ok(native(10))).expect("the retry is not a halt");
        assert!(matches!(&second, Status::Saved(path) if path.ends_with("saves/autosave.sav")));
        assert_eq!(std::fs::read(slot(&root)).unwrap(), native(10));

        // A later failure never damages the slot that is already there.
        let third = attempt(Some(&root), captured, |_, _| Err("encoder refused".into())).unwrap();
        assert!(matches!(
            third,
            Status::Failed {
                error: Failure::Encoding(_),
                ..
            }
        ));
        assert_eq!(std::fs::read(slot(&root)).unwrap(), native(10));
    }

    #[test]
    fn missing_profile_and_unwritable_profile_are_recoverable() {
        let none = attempt(None, captured, |_, _| Ok(native(1))).unwrap();
        assert_eq!(
            none,
            Status::Failed {
                destination: None,
                error: Failure::MissingSelectedProfile
            }
        );
        // A regular file where the profile directory must be: the slot cannot
        // be prepared (the same failure class as a read-only or full disk).
        let scratch = ScratchDirectory::new("AUTOSAVE_FLOW_UNWRITABLE");
        let blocked = scratch.0.join("profile");
        std::fs::write(&blocked, b"x").unwrap();
        let status = attempt(Some(&blocked), captured, |_, _| Ok(native(2))).unwrap();
        assert!(matches!(
            status,
            Status::Failed {
                error: Failure::Storage(_),
                ..
            }
        ));
    }

    /// A read-only profile (permission denied) is a save failure, not a halt.
    #[cfg(unix)]
    #[test]
    fn read_only_save_directory_is_recoverable_then_succeeds_once_writable() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = ScratchDirectory::new("AUTOSAVE_FLOW_READONLY");
        let root = scratch.0.join("profile");
        attempt(Some(&root), captured, |_, _| Ok(native(1))).unwrap();
        let saves = root.join("saves");
        let writable = std::fs::metadata(&saves).unwrap().permissions();
        std::fs::set_permissions(&saves, std::fs::Permissions::from_mode(0o555)).unwrap();
        let denied = attempt(Some(&root), captured, |_, _| Ok(native(2)));
        std::fs::set_permissions(&saves, writable).unwrap();
        let denied = denied.expect("permission denied is not a halt");
        // Running as root bypasses directory permissions; then it simply saves.
        match denied {
            Status::Failed {
                error: Failure::Storage(_),
                ..
            } => assert_eq!(std::fs::read(slot(&root)).unwrap(), native(1)),
            Status::Saved(_) => {}
            other => panic!("unexpected {other:?}"),
        }
        let retried = attempt(Some(&root), captured, |_, _| Ok(native(3))).unwrap();
        assert!(matches!(retried, Status::Saved(_)));
        assert_eq!(std::fs::read(slot(&root)).unwrap(), native(3));
    }

    /// A dead camera worker or a retirement is the one thing that halts.
    #[test]
    fn dead_worker_and_retirement_halt_instead_of_reporting_a_save_failure() {
        let scratch = ScratchDirectory::new("AUTOSAVE_FLOW_HALT");
        let root = scratch.0.join("profile");
        let dead = attempt(
            Some(&root),
            || {
                Err(CaptureError::Halt(Halt::Fatal(
                    "Camera event-thread inbox disconnected".into(),
                )))
            },
            |_, _| unreachable!(),
        );
        assert_eq!(
            dead.unwrap_err(),
            Halt::Fatal("Camera event-thread inbox disconnected".into())
        );
        let retired = attempt(
            Some(&root),
            || Err(CaptureError::Halt(Halt::Retired)),
            |_, _| unreachable!(),
        );
        assert_eq!(retired.unwrap_err(), Halt::Retired);
        assert!(!slot(&root).exists());
    }
}

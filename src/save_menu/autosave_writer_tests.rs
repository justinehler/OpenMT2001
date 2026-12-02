//! Fixed-slot and failure-preservation regressions.
use super::*;
use crate::fixtures::ScratchDirectory;
use std::{fs::OpenOptions, io::Write};
fn native(cash: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [0x2000u32, 16, 7, 12, cash, 3, u32::MAX, 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}
#[test]
fn fixed_autosave_first_replace_and_profiles_are_exact() {
    let scratch = ScratchDirectory::new("TEST_SCRATCH");
    let a = selected_profile_root(&scratch.0, b"Alice");
    let b = selected_profile_root(&scratch.0, b"Bob");
    let path = PreparedAutosave::prepare(&a)
        .unwrap()
        .publish(native(10))
        .unwrap();
    assert_eq!(
        path,
        fs::canonicalize(&a)
            .unwrap()
            .join("saves")
            .join("autosave.sav")
    );
    assert_eq!(
        PreparedAutosave::prepare(&a)
            .unwrap()
            .publish(native(30))
            .unwrap(),
        path
    );
    PreparedAutosave::prepare(&b)
        .unwrap()
        .publish(native(20))
        .unwrap();
    assert_eq!(fs::read(path).unwrap(), native(30));
    assert_eq!(fs::read(b.join("saves/autosave.sav")).unwrap(), native(20));
    assert_eq!(
        list_slots(&a)
            .unwrap()
            .iter()
            .map(|slot| slot.id.as_str())
            .collect::<Vec<_>>(),
        ["autosave.sav"]
    );
}
#[test]
fn manual_autosave_names_are_replaced_by_each_midnight_write() {
    let scratch = ScratchDirectory::new("TEST_SCRATCH");
    for (index, name) in ["Autosave", "AUTOSAVE", "autosave"].into_iter().enumerate() {
        let root = scratch.0.join(index.to_string());
        let path = write_target(&root, &Target::NewName(name.into()), &native(10)).unwrap();
        let mut clock = crate::clock::Clock {
            calendar: [23, 0, 0, 23, 0],
            timing: [0; 6],
        };
        let mut controls = crate::clock::Controls {
            years_per_day: 1,
            suppress_rollover_query: true,
            rollover_events_enabled: false,
            autosave_disabled: false,
        };
        for cash in [20, 30] {
            clock.calendar[0] = 23;
            let mut published = None;
            clock.advance_hour(&mut controls, |event, clock, _| {
                if event == crate::clock::Event::Autosave {
                    assert_eq!(clock.hour(), 0);
                    published = Some(
                        PreparedAutosave::prepare(&root)
                            .unwrap()
                            .publish(native(cash))
                            .unwrap(),
                    );
                }
                true
            });
            assert_eq!(published.as_ref(), Some(&path));
            assert_eq!(fs::read(&path).unwrap(), native(cash));
            let slots = list_slots(&root).unwrap();
            assert_eq!(slots.len(), 1);
            assert_eq!(slots[0].id, format!("{name}.sav"));
            assert_eq!(slots[0].metadata, Ok([7, 12, cash, 3]));
            assert_eq!(
                fs::read_dir(path.parent().unwrap())
                    .unwrap()
                    .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
                    .count(),
                1
            );
        }
    }
}
#[test]
fn trailing_dots_and_spaces_save_list_load_and_overwrite() {
    let scratch = ScratchDirectory::new("TEST_SCRATCH");
    for (index, name) in ["trip.", "trip ", "...", "   ", ". . "]
        .into_iter()
        .enumerate()
    {
        let root = scratch.0.join(index.to_string());
        let path = write_target(&root, &Target::NewName(name.into()), &native(10)).unwrap();
        let slots = list_slots(&root).unwrap();
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].name, name);
        assert_eq!(slots[0].id, format!("{name}.sav"));
        assert_eq!(path.file_name().unwrap(), slots[0].id.as_str());
        let bytes = fs::read(&path).unwrap();
        assert_eq!(bytes, native(10));
        assert!(crate::save::SaveFile::parse(&bytes).is_ok());
        assert_eq!(
            write_target(
                &root,
                &Target::ExistingSlot(slots[0].id.clone()),
                &native(20)
            )
            .unwrap(),
            path
        );
        assert_eq!(fs::read(&path).unwrap(), native(20));
        assert_eq!(list_slots(&root).unwrap()[0].metadata, Ok([7, 12, 20, 3]));
        assert_eq!(
            fs::read_dir(path.parent().unwrap())
                .unwrap()
                .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
                .count(),
            1
        );
    }
    for name in ["", ".", ".."] {
        assert!(write_target(&scratch.0, &Target::NewName(name.into()), &native(10)).is_err());
    }
}
#[test]
fn manual_autosave_is_preserved_when_encoding_writing_or_renaming_fails() {
    let scratch = ScratchDirectory::new("TEST_SCRATCH");
    let path = write_target(&scratch.0, &Target::NewName("Autosave".into()), &native(10)).unwrap();
    assert!(
        PreparedAutosave::prepare(&scratch.0)
            .unwrap()
            .publish(vec![1])
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), native(10));

    let mut prepared = PreparedAutosave::prepare(&scratch.0).unwrap();
    prepared.stage.fail_writes();
    assert!(prepared.publish(native(20)).is_err());
    assert_eq!(fs::read(&path).unwrap(), native(10));

    let prepared = PreparedAutosave::prepare(&scratch.0).unwrap();
    let stage = prepared.stage.staging_path().to_owned();
    fs::remove_file(&stage).unwrap();
    assert!(prepared.publish(native(30)).is_err());
    assert_eq!(fs::read(&path).unwrap(), native(10));
    assert_eq!(
        fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
            .count(),
        1
    );
}
#[test]
fn encoding_write_and_publish_failures_preserve_prior_without_permission_changes() {
    let scratch = ScratchDirectory::new("TEST_SCRATCH");
    let root = scratch.0.join("profile");
    let path = PreparedAutosave::prepare(&root)
        .unwrap()
        .publish(native(17))
        .unwrap();
    assert!(
        PreparedAutosave::prepare(&root)
            .unwrap()
            .publish(vec![1, 2, 3])
            .is_err()
    );
    let mut prepared = PreparedAutosave::prepare(&root).unwrap();
    // A real read-only handle gives write_all an I/O error; no chmod/elevation.
    prepared.stage.fail_writes();
    assert!(prepared.publish(native(31)).is_err());
    assert_eq!(fs::read(&path).unwrap(), native(17));
    let prepared = PreparedAutosave::prepare(&root).unwrap();
    let actual_temporary = prepared.stage.staging_path().to_owned();
    fs::remove_file(&actual_temporary).unwrap();
    assert!(prepared.publish(native(47)).is_err());
    assert_eq!(fs::read(&path).unwrap(), native(17));
    assert_eq!(
        fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
            .count(),
        1
    );
}
#[test]
fn abandoned_capture_and_failed_write_allow_retry_in_the_same_fixed_slot() {
    let scratch = ScratchDirectory::new("TEST_SCRATCH");
    let root = scratch.0.join("profile");
    let prior = native(17);
    let path = PreparedAutosave::prepare(&root)
        .unwrap()
        .publish(prior.clone())
        .unwrap();
    let directory = path.parent().unwrap();

    // The host prepares storage before asking the camera/encoder. An early
    // unsupported-state return drops this request without calling publish.
    let prepared = PreparedAutosave::prepare(&root).unwrap();
    let stage = prepared.stage.staging_path().to_owned();
    assert!(stage.is_file());
    drop(prepared);
    assert!(!stage.exists());
    assert_eq!(fs::read(&path).unwrap(), prior);

    // Exercise an actual write error, then a fresh request in this process.
    // Filesystem contents, rather than the codec, are the recovery oracle.
    let mut prepared = PreparedAutosave::prepare(&root).unwrap();
    let stage = prepared.stage.staging_path().to_owned();
    prepared.stage.fail_writes();
    assert!(prepared.publish(native(31)).is_err());
    assert!(!stage.exists());
    assert_eq!(fs::read(&path).unwrap(), prior);
    assert_eq!(
        fs::read_dir(directory)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
            .count(),
        1
    );

    assert_eq!(
        PreparedAutosave::prepare(&root)
            .unwrap()
            .publish(native(47))
            .unwrap(),
        path
    );
    assert_eq!(fs::read(&path).unwrap(), native(47));
    assert_eq!(
        fs::read_dir(directory)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
            .count(),
        1
    );
}
#[test]
fn fixed_slot_refuses_directory_case_collision_and_changed_slot() {
    let scratch = ScratchDirectory::new("TEST_SCRATCH");
    let root = scratch.0.join("profile");
    let directory = writable_directory(&root).unwrap();
    fs::create_dir(directory.join("autosave.sav")).unwrap();
    assert!(PreparedAutosave::prepare(&root).is_err());
    fs::remove_dir(directory.join("autosave.sav")).unwrap();
    let prepared = PreparedAutosave::prepare(&root).unwrap();
    fs::write(directory.join("autosave.sav"), native(29)).unwrap();
    assert!(prepared.publish(native(41)).is_err());
    assert_eq!(
        fs::read(directory.join("autosave.sav")).unwrap(),
        native(29)
    );
}
#[test]
fn fixed_slot_refuses_two_case_variants_when_the_filesystem_allows_them() {
    let scratch = ScratchDirectory::new("TEST_SCRATCH");
    let directory = writable_directory(&scratch.0).unwrap();
    let manual = directory.join("Autosave.sav");
    let lower = directory.join("autosave.sav");
    fs::write(&manual, native(10)).unwrap();
    let prepared = PreparedAutosave::prepare(&scratch.0).unwrap();
    let mut file = match OpenOptions::new().write(true).create_new(true).open(&lower) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => return,
        Err(error) => panic!("Create second case variant: {error}"),
    };
    file.write_all(&native(20)).unwrap();
    drop(file);
    assert!(PreparedAutosave::prepare(&scratch.0).is_err());
    assert!(prepared.publish(native(30)).is_err());
    assert_eq!(fs::read(manual).unwrap(), native(10));
    assert_eq!(fs::read(lower).unwrap(), native(20));
    assert_eq!(
        fs::read_dir(directory)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
            .count(),
        2
    );
}
#[cfg(unix)]
#[test]
fn fixed_slot_refuses_symlink_without_touching_target() {
    let scratch = ScratchDirectory::new("TEST_SCRATCH");
    let root = scratch.0.join("profile");
    let directory = writable_directory(&root).unwrap();
    let target = scratch.0.join("untouched.sav");
    fs::write(&target, native(53)).unwrap();
    std::os::unix::fs::symlink(&target, directory.join("autosave.sav")).unwrap();
    assert!(PreparedAutosave::prepare(&root).is_err());
    assert_eq!(fs::read(target).unwrap(), native(53));
}

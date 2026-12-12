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
    assert_eq!(fs::read(&path).unwrap(), native(30));
    assert_eq!(
        fs::read(a.join("saves/autosave-2.sav")).unwrap(),
        native(10)
    );
    assert_eq!(fs::read(b.join("saves/autosave.sav")).unwrap(), native(20));
    assert_eq!(
        list_slots(&a)
            .unwrap()
            .iter()
            .map(|slot| slot.id.as_str())
            .collect::<Vec<_>>(),
        ["autosave.sav", "autosave-2.sav"]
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
        for (step, cash) in [20u32, 30].into_iter().enumerate() {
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
            let expected_len = step + 2;
            assert_eq!(slots.len(), expected_len);
            assert_eq!(slots[0].id, format!("{name}.sav"));
            assert_eq!(slots[0].metadata, Ok([7, 12, cash, 3]));
            assert_eq!(
                fs::read_dir(path.parent().unwrap())
                    .unwrap()
                    .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
                    .count(),
                expected_len
            );
        }
        assert_eq!(
            fs::read(path.parent().unwrap().join("autosave-2.sav")).unwrap(),
            native(20)
        );
        assert_eq!(
            fs::read(path.parent().unwrap().join("autosave-3.sav")).unwrap(),
            native(10)
        );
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
    assert_eq!(fs::read(directory.join("autosave-2.sav")).unwrap(), prior);
    assert_eq!(
        fs::read_dir(directory)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
            .count(),
        2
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

#[test]
fn rolling_autosave_ring_rotates_first_through_seventh_and_caps_at_five() {
    let scratch = ScratchDirectory::new("AUTOSAVE_RING_5");
    let root = selected_profile_root(&scratch.0, b"RingPlayer");
    let saves = root.join("saves");

    for save_num in 1u32..=7 {
        let path = PreparedAutosave::prepare(&root)
            .unwrap()
            .publish(native(save_num * 100))
            .unwrap();
        assert_eq!(path.file_name().unwrap(), "autosave.sav");

        let kept = (save_num as usize).min(DEFAULT_AUTOSAVE_RING_SIZE);
        let slots = list_slots(&root).unwrap();
        let expected_ids: Vec<String> = (1..=kept)
            .map(|slot| {
                if slot == 1 {
                    "autosave.sav".to_owned()
                } else {
                    format!("autosave-{slot}.sav")
                }
            })
            .collect();
        assert_eq!(
            slots.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
            expected_ids,
            "after save #{save_num}"
        );
        for slot in 1..=kept {
            let expected_cash = (save_num + 1 - slot as u32) * 100;
            let file_path = saves.join(&expected_ids[slot - 1]);
            assert_eq!(
                fs::read(&file_path).unwrap(),
                native(expected_cash),
                "save #{save_num}, slot {slot}"
            );
            assert_eq!(slots[slot - 1].metadata, Ok([7, 12, expected_cash, 3]));
        }
        assert!(!saves.join("autosave-6.sav").exists());
    }
}

#[test]
fn rolling_autosave_ring_supports_configurable_size_and_rejects_zero() {
    let scratch = ScratchDirectory::new("AUTOSAVE_RING_CONFIG");
    let root = scratch.0.join("profile");
    assert!(PreparedAutosave::prepare_with_ring_size(&root, 0).is_err());

    for save_num in 1u32..=5 {
        PreparedAutosave::prepare_with_ring_size(&root, 3)
            .unwrap()
            .publish(native(save_num))
            .unwrap();
    }
    let slots = list_slots(&root).unwrap();
    assert_eq!(
        slots.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["autosave.sav", "autosave-2.sav", "autosave-3.sav"]
    );
    assert_eq!(
        fs::read(root.join("saves/autosave.sav")).unwrap(),
        native(5)
    );
    assert_eq!(
        fs::read(root.join("saves/autosave-2.sav")).unwrap(),
        native(4)
    );
    assert_eq!(
        fs::read(root.join("saves/autosave-3.sav")).unwrap(),
        native(3)
    );
    assert!(!root.join("saves/autosave-4.sav").exists());

    // Ring size 1 behaves as overwrite-in-place with no rotated copies.
    let single = scratch.0.join("single");
    for save_num in 1u32..=3 {
        PreparedAutosave::prepare_with_ring_size(&single, 1)
            .unwrap()
            .publish(native(save_num))
            .unwrap();
    }
    assert_eq!(
        list_slots(&single)
            .unwrap()
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        ["autosave.sav"]
    );
    assert_eq!(
        fs::read(single.join("saves/autosave.sav")).unwrap(),
        native(3)
    );
}

#[test]
fn rolling_autosave_ring_handles_missing_and_corrupt_intermediate_slots_cleanly() {
    let scratch = ScratchDirectory::new("AUTOSAVE_RING_GAPS");
    let root = scratch.0.join("profile");
    let saves = root.join("saves");

    for save_num in 1u32..=4 {
        PreparedAutosave::prepare(&root)
            .unwrap()
            .publish(native(save_num * 10))
            .unwrap();
    }
    // Now: 1=40, 2=30, 3=20, 4=10. Remove slot 2 and corrupt slot 3.
    fs::remove_file(saves.join("autosave-2.sav")).unwrap();
    fs::write(saves.join("autosave-3.sav"), b"corrupt-bytes").unwrap();

    // Next autosave fills the gap at slot 2 without losing slot 3 or slot 4.
    PreparedAutosave::prepare(&root)
        .unwrap()
        .publish(native(50))
        .unwrap();
    assert_eq!(fs::read(saves.join("autosave.sav")).unwrap(), native(50));
    assert_eq!(fs::read(saves.join("autosave-2.sav")).unwrap(), native(40));
    assert_eq!(
        fs::read(saves.join("autosave-3.sav")).unwrap(),
        b"corrupt-bytes"
    );
    assert_eq!(fs::read(saves.join("autosave-4.sav")).unwrap(), native(10));

    // Listing stays chronologically ordered and exposes healthy metadata while
    // keeping the corrupt intermediate slot readable as Err metadata.
    let slots = list_slots(&root).unwrap();
    assert_eq!(
        slots.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        [
            "autosave.sav",
            "autosave-2.sav",
            "autosave-3.sav",
            "autosave-4.sav"
        ]
    );
    assert_eq!(slots[0].metadata, Ok([7, 12, 50, 3]));
    assert_eq!(slots[1].metadata, Ok([7, 12, 40, 3]));
    assert!(slots[2].metadata.is_err());
    assert_eq!(slots[3].metadata, Ok([7, 12, 10, 3]));

    // Three more autosaves push the corrupt slot through 4 -> 5 -> evicted.
    for save_num in [60u32, 70, 80] {
        PreparedAutosave::prepare(&root)
            .unwrap()
            .publish(native(save_num))
            .unwrap();
    }
    let final_slots = list_slots(&root).unwrap();
    assert_eq!(
        final_slots
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        [
            "autosave.sav",
            "autosave-2.sav",
            "autosave-3.sav",
            "autosave-4.sav",
            "autosave-5.sav",
        ]
    );
    assert_eq!(fs::read(saves.join("autosave.sav")).unwrap(), native(80));
    assert_eq!(fs::read(saves.join("autosave-2.sav")).unwrap(), native(70));
    assert_eq!(fs::read(saves.join("autosave-3.sav")).unwrap(), native(60));
    assert_eq!(fs::read(saves.join("autosave-4.sav")).unwrap(), native(50));
    assert_eq!(fs::read(saves.join("autosave-5.sav")).unwrap(), native(40));
}

#[test]
fn failed_publish_or_nonregular_ring_slot_preserves_entire_ring() {
    let scratch = ScratchDirectory::new("AUTOSAVE_RING_ATOMIC");
    let root = scratch.0.join("profile");
    let saves = root.join("saves");

    for save_num in 1u32..=3 {
        PreparedAutosave::prepare(&root)
            .unwrap()
            .publish(native(save_num))
            .unwrap();
    }
    // Invalid save bytes must not rotate anything.
    assert!(
        PreparedAutosave::prepare(&root)
            .unwrap()
            .publish(vec![1, 2, 3])
            .is_err()
    );
    // Removed staging file must not rotate slot 1 away.
    let prepared = PreparedAutosave::prepare(&root).unwrap();
    let stage = prepared.stage.staging_path().to_owned();
    fs::remove_file(&stage).unwrap();
    assert!(prepared.publish(native(99)).is_err());

    assert_eq!(fs::read(saves.join("autosave.sav")).unwrap(), native(3));
    assert_eq!(fs::read(saves.join("autosave-2.sav")).unwrap(), native(2));
    assert_eq!(fs::read(saves.join("autosave-3.sav")).unwrap(), native(1));
    assert!(!saves.join("autosave-4.sav").exists());

    // A directory occupying autosave-4.sav refuses rotation before touching slot 1.
    fs::create_dir(saves.join("autosave-4.sav")).unwrap();
    assert!(
        PreparedAutosave::prepare(&root)
            .unwrap()
            .publish(native(4))
            .is_err()
    );
    assert_eq!(fs::read(saves.join("autosave.sav")).unwrap(), native(3));
    assert_eq!(fs::read(saves.join("autosave-2.sav")).unwrap(), native(2));
    assert_eq!(fs::read(saves.join("autosave-3.sav")).unwrap(), native(1));
}

#[test]
fn save_entries_order_autosave_ring_chronologically_among_other_saves() {
    let mut names = [
        "Zeta.sav",
        "autosave-5.sav",
        "autosave-2.sav",
        "autosave-10.sav",
        "autosave.sav",
        "Alpha.sav",
        "autosave-4.sav",
        "autosave-3.sav",
        "quicksave.sav",
    ];
    names.sort_by(|a, b| compare_save_entries(a, b));
    assert_eq!(
        names,
        [
            "Alpha.sav",
            "autosave.sav",
            "autosave-2.sav",
            "autosave-3.sav",
            "autosave-4.sav",
            "autosave-5.sav",
            "autosave-10.sav",
            "quicksave.sav",
            "Zeta.sav",
        ]
    );
}

#[test]
fn quicksave_atomic_write_replace_lookup_and_isolation() {
    let scratch = ScratchDirectory::new("QUICKSAVE_STORAGE");
    let alice = selected_profile_root(&scratch.0, b"Alice");
    let bob = selected_profile_root(&scratch.0, b"Bob");

    // Absent quicksave returns None without creating directories.
    assert_eq!(quicksave_path(&alice).unwrap(), None);
    assert!(!alice.exists());

    // Write an autosave first; quick-saving must never rotate or alter it.
    PreparedAutosave::prepare(&alice)
        .unwrap()
        .publish(native(10))
        .unwrap();

    let first = write_quicksave(&alice, &native(100)).unwrap();
    assert_eq!(first.file_name().unwrap(), QUICKSAVE_FILENAME);
    assert_eq!(quicksave_path(&alice).unwrap(), Some(first.clone()));
    assert_eq!(quicksave_path(&bob).unwrap(), None);
    assert_eq!(fs::read(&first).unwrap(), native(100));

    // Second quick-save atomically replaces quicksave.sav.
    let second = write_quicksave(&alice, &native(200)).unwrap();
    assert_eq!(second, first);
    assert_eq!(fs::read(&second).unwrap(), native(200));

    // Invalid bytes leave the previous quicksave.sav untouched.
    assert!(write_quicksave(&alice, &[1, 2, 3]).is_err());
    assert_eq!(fs::read(&second).unwrap(), native(200));

    // Autosave ring remained untouched.
    assert_eq!(
        list_slots(&alice)
            .unwrap()
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        ["autosave.sav", "quicksave.sav"]
    );
}

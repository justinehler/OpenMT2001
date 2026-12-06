//! Each way a typed save name is refused has its own plain sentence, on every
//! operating system, and is told apart from a failed write.
use super::*;
use crate::fixtures::ScratchDirectory;

fn native() -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [0x2000u32, 16, 7, 12, 1, 3, u32::MAX, 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}
fn refusal(name: &str) -> String {
    validate_stem(name, true).expect_err(name)
}

#[test]
fn windows_reserved_names_are_refused_with_their_own_sentence_on_every_system() {
    // Valid file names on Linux and macOS, reserved on Windows: refused here
    // too, so a save can move between machines.
    for name in [
        "con", "CON", "Con", "prn", "aux", "nul", "com1", "COM9", "lpt1", "Lpt9", "con.sav",
        "con.txt", "NUL.x.y", "com1.", "con ", "aux  ",
    ] {
        let error = refusal(name);
        assert!(
            error.starts_with("That name is reserved by Windows"),
            "{name}: {error}"
        );
        assert!(is_name_refusal(&error));
    }
    // Close to a reserved name but fine.
    for name in [
        "console", "com", "com10", "lpt", "comm1", "xcon", "con-1", "com0",
    ] {
        assert!(validate_stem(name, true).is_ok(), "{name}");
    }
}

#[test]
fn characters_file_names_cannot_hold_are_refused_with_their_own_sentence() {
    for name in [
        "a<b", "a>b", "a:b", "a\"b", "a/b", "a\\b", "a|b", "a?b", "a*b", "a\u{1}b", "a\tb", "a\nb",
        "\u{7f}",
    ] {
        let error = refusal(name);
        assert!(
            error.starts_with("That name has a character file names cannot hold"),
            "{name:?}: {error}"
        );
        assert!(is_name_refusal(&error));
    }
}

#[test]
fn an_empty_name_and_names_of_only_dots_are_refused_with_their_own_sentences() {
    assert!(refusal("").starts_with("That name is empty."));
    for name in [".", ".."] {
        assert!(
            refusal(name).starts_with("That name is only dots"),
            "{name}"
        );
    }
}

#[test]
fn names_that_are_too_long_or_cannot_be_stored_have_their_own_sentences() {
    let long = refusal(&"x".repeat(NAME_CAP + 1));
    assert!(
        long.starts_with("That name is too long. Use at most 128 characters."),
        "{long}"
    );
    let bytes = refusal(&"\u{e9}".repeat(126));
    assert!(
        bytes.starts_with("That name is too long for the file system."),
        "{bytes}"
    );
    assert!(refusal("\u{4e2d}").starts_with("That name has a letter the game cannot store."));
    for error in [long, bytes] {
        assert!(is_name_refusal(&error));
    }
}

#[test]
fn what_the_engine_always_accepted_is_still_accepted() {
    // Not refused, so no sentence: a trailing dot or space and spaces only end
    // up inside "name.sav", a valid file name everywhere.
    for name in ["trip.", "trip ", "...", "   ", ". . ", "a b", "caf\u{e9}"] {
        assert!(validate_stem(name, true).is_ok(), "{name:?}");
    }
}

#[test]
fn a_name_in_use_and_a_failed_write_are_told_apart() {
    let scratch = ScratchDirectory::new("SAVE_NAME_REFUSAL");
    let root = scratch.0.join("profile");
    write_target(&root, &Target::NewName("Keep".into()), &native()).unwrap();
    let used = write_target(&root, &Target::NewName("keep".into()), &native()).unwrap_err();
    assert_eq!(used, "That name is already used by another saved game.");
    assert!(is_name_refusal(&used) && is_name_refusal(&format!("Save failed: {used}")));
    // A refused name never reaches the disk.
    let con = write_target(&root, &Target::NewName("con".into()), &native()).unwrap_err();
    assert!(is_name_refusal(&con));
    assert_eq!(list_slots(&root).unwrap().len(), 1);
    // A write that fails because the folder cannot be written is not a name problem.
    let blocked = scratch.0.join("blocked");
    std::fs::create_dir_all(&blocked).unwrap();
    std::fs::write(blocked.join("saves"), b"x").unwrap();
    let write = write_target(&blocked, &Target::NewName("Fine".into()), &native()).unwrap_err();
    assert!(!is_name_refusal(&write), "{write}");
    assert!(!is_name_refusal("Write V2 save: No space left on device"));
}

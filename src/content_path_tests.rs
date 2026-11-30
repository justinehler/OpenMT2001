//! Authored trees whose letter case differs from the requested names. The same
//! assertions hold on case-sensitive and case-insensitive filesystems.
use super::*;
use std::io::Write;

fn write(root: &Path, name: &str, bytes: &[u8]) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn every_component_below_the_root_matches_any_letter_case() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "SCRIPTS/NET1/InitialPref.LUA", b"prefs");
    for name in [
        "scripts/net1/initialpref.lua",
        "Scripts/Net1/initialPref.lua",
        "SCRIPTS/NET1/InitialPref.LUA",
    ] {
        assert_eq!(fs::read(temp.path().content_join(name)).unwrap(), b"prefs");
    }
    // One component at a time resolves the same file.
    let folder = temp.path().content_join("scripts").content_join("net1");
    assert_eq!(
        fs::read(folder.content_join("initialpref.lua")).unwrap(),
        b"prefs"
    );
}

#[test]
fn absent_names_keep_the_requested_spelling_below_what_was_found() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "NET1/hub.lua", b"hub");
    let absent = temp.path().content_join("net1/Ai.lua");
    assert_eq!(absent.file_name().unwrap(), "Ai.lua");
    assert!(absent.parent().unwrap().is_dir());
    assert_eq!(
        fs::read(&absent).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert_eq!(
        temp.path().content_join("gone/deeper.lua"),
        temp.path().join("gone/deeper.lua")
    );
    assert_eq!(entry(temp.path(), "gone").unwrap(), None);
}

#[test]
fn entries_are_reported_in_their_stored_spelling() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "SHIPHORN.WAV", b"sample");
    assert_eq!(
        entry(temp.path(), "shiphorn.wav").unwrap(),
        Some(temp.path().join("SHIPHORN.WAV"))
    );
}

#[test]
fn exact_spelling_wins_and_case_only_duplicates_are_never_guessed() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "net1/hub.lua", b"lower");
    // A case-insensitive filesystem cannot hold the duplicate at all.
    match fs::create_dir(temp.path().join("NET1")) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return,
        Err(error) => panic!("create case-distinct folder: {error}"),
    }
    write(temp.path(), "NET1/hub.lua", b"upper");
    for (name, bytes) in [("net1/hub.lua", "lower"), ("NET1/hub.lua", "upper")] {
        assert_eq!(
            fs::read_to_string(temp.path().content_join(name)).unwrap(),
            bytes
        );
    }
    assert!(!temp.path().content_join("Net1/hub.lua").exists());
    let error = entry(temp.path(), "Net1").unwrap_err();
    assert!(error.to_string().contains("ambiguous"));
}

#[cfg(unix)]
#[test]
fn a_remembered_listing_is_read_again_when_its_folder_changes() {
    let temp = tempfile::tempdir().unwrap();
    write(temp.path(), "First.lua", b"1");
    let age = |seconds| {
        let when = SystemTime::now() - Duration::from_secs(seconds);
        fs::File::open(temp.path())
            .unwrap()
            .set_modified(when)
            .unwrap();
    };
    age(600);
    assert!(entry(temp.path(), "first.lua").unwrap().is_some());
    assert!(Arc::ptr_eq(
        &listing(temp.path()).unwrap(),
        &listing(temp.path()).unwrap()
    ));
    let mut file = fs::File::create(temp.path().join("Second.lua")).unwrap();
    file.write_all(b"2").unwrap();
    age(300);
    assert!(entry(temp.path(), "second.lua").unwrap().is_some());
}

#[test]
fn language_banks_load_whatever_case_their_files_use() {
    let temp = tempfile::tempdir().unwrap();
    // One authored four-byte row, in the bank's length table and text.
    write(temp.path(), "TYCOON.OFF", &4u16.to_le_bytes());
    write(temp.path(), "Tycoon.Bin", b"text");
    let bank = crate::packed_language::PackedLanguage::load(&temp.path().join("tycoon")).unwrap();
    assert_eq!(bank.row_count(), 1);
}

use super::{original_case_path, original_case_path_or_missing};
use std::{fs, io::ErrorKind};

use openmt2001::fixtures::ScratchDirectory;

#[test]
fn lower_case_request_returns_on_disk_spelling_on_every_filesystem() {
    let root = ScratchDirectory::new("TEST_SCRATCH");
    let disk = root.0.join("SHIPHORN.WAV");
    fs::write(&disk, b"sample").unwrap();
    for name in ["shiphorn.wav", "ShipHorn.wav", "SHIPHORN.WAV"] {
        let resolved = original_case_path(&root.0.join(name)).unwrap();
        assert_eq!(resolved, disk);
        assert_eq!(fs::read(resolved).unwrap(), b"sample");
    }
    assert!(original_case_path(&root.0.join("missing.wav")).is_err());
}

#[test]
fn exact_spelling_wins_and_multiple_folded_matches_are_rejected() {
    let root = ScratchDirectory::new("TEST_SCRATCH");
    fs::write(root.0.join("cue.wav"), []).unwrap();
    // Probe the filesystem rather than the OS: macOS and Windows can also
    // mount case-sensitive volumes. A case-insensitive volume has no collision.
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root.0.join("Cue.wav"))
    {
        Ok(file) => drop(file),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            assert_eq!(
                original_case_path(&root.0.join("CUE.WAV")).unwrap(),
                root.0.join("cue.wav")
            );
            return;
        }
        Err(error) => panic!("create case-distinct sound: {error}"),
    }
    // Pin the Linux/case-sensitive policy: both exact spellings work, while
    // a third spelling never picks a directory-iteration-dependent winner.
    for name in ["cue.wav", "Cue.wav"] {
        assert_eq!(
            original_case_path(&root.0.join(name)).unwrap(),
            root.0.join(name)
        );
    }
    assert!(
        original_case_path(&root.0.join("CUE.WAV"))
            .unwrap_err()
            .contains("ambiguous")
    );
    fs::write(root.0.join("cUe.wav"), []).unwrap();
    for name in ["cue.wav", "Cue.wav", "cUe.wav"] {
        assert_eq!(
            original_case_path(&root.0.join(name)).unwrap(),
            root.0.join(name)
        );
    }
}

#[test]
fn disk_resolution_does_not_merge_case_sensitive_effect_request_keys() {
    use crate::audio_bus::effects::{Owner, Request};
    let root = ScratchDirectory::new("TEST_SCRATCH");
    fs::write(root.0.join("CUE.WAV"), []).unwrap();
    let (mixer, _output) = rodio::mixer::mixer(1, 22_050);
    let mut owner = Owner::default();
    let request = |name| Request {
        name,
        streamed: false,
        looping: true,
        unique: true,
    };
    for name in ["cue.wav", "Cue.wav"] {
        assert_eq!(
            original_case_path(&root.0.join(name)).unwrap(),
            root.0.join("CUE.WAV")
        );
        assert!(owner.request(&mixer, request(name), &[0.5; 64], 1.).is_some());
        assert!(owner.request(&mixer, request(name), &[0.5; 64], 1.).is_none());
    }
}

#[test]
fn a_missing_file_or_folder_is_told_apart_from_other_lookup_failures() {
    let root = ScratchDirectory::new("TEST_SCRATCH");
    let (error, missing) = original_case_path_or_missing(&root.0.join("none.mp3")).unwrap_err();
    assert!(missing && error.contains("original sound missing"), "{error}");
    // The whole folder is absent: the os error names the path, not FFmpeg.
    let (error, missing) =
        original_case_path_or_missing(&root.0.join("sound/music/menu.mp3")).unwrap_err();
    assert!(missing, "{error}");
    assert!(error.contains("sound/music") || error.contains("sound\\music"), "{error}");
    assert!(!error.contains("FFmpeg"), "{error}");
}

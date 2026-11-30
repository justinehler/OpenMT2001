use super::original_case_path;
use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let base = openmt2001::fixtures::scratch("TEST_SCRATCH");
        fs::create_dir_all(&base).unwrap();
        // Tests run in parallel, and some clocks are coarse enough to give two
        // of them the same time.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = base.join(format!(
            "sound-case-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn lower_case_request_returns_on_disk_spelling_on_every_filesystem() {
    let root = Scratch::new();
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
    let root = Scratch::new();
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
    let root = Scratch::new();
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

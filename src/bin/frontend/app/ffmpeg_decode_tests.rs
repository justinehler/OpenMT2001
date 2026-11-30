//! Private original-backed audit of the actual movie/audio command path.
use super::command;
use sha2::{Digest, Sha256};
use std::path::Path;

#[test]
#[ignore = "requires INSTALLER, FFMPEG and REFERENCE_FFMPEG fixtures"]
fn bundled_ffmpeg_matches_every_shipped_compressed_stream() {
    // This optional packaging audit is not part of ordinary fixture runs.
    let Some(reference) = openmt2001::fixtures::optional("REFERENCE_FFMPEG") else {
        eprintln!("skipped decoder comparison: REFERENCE_FFMPEG fixture is not configured");
        return;
    };
    let root = openmt2001::fixtures::path("INSTALLER");
    let bundled = openmt2001::fixtures::path("FFMPEG");
    let movie = root.join("Standard/infogrames.mpg");
    compare(
        &bundled,
        &reference,
        &movie,
        &[
            "-an",
            "-vf",
            "scale=320:240,fps=25",
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
        ],
    );
    compare(
        &bundled,
        &reference,
        &movie,
        &["-vn", "-ac", "2", "-ar", "44100", "-f", "f32le"],
    );
    let mut music: Vec<_> = std::fs::read_dir(root.join("Standard/sound/music"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("wma"))
        })
        .collect();
    music.sort();
    assert_eq!(music.len(), 10, "audit every shipped compressed music file");
    for path in music {
        compare(
            &bundled,
            &reference,
            &path,
            &["-vn", "-ac", "2", "-ar", "44100", "-f", "f32le"],
        );
    }
}

fn compare(bundled: &Path, reference: &Path, input: &Path, args: &[&str]) {
    let actual = command(bundled, input, args).unwrap();
    let expected = command(reference, input, args).unwrap();
    assert!(!actual.is_empty());
    let actual_hash = Sha256::digest(&actual);
    assert_eq!(
        actual_hash,
        Sha256::digest(&expected),
        "{} {args:?}",
        input.file_name().unwrap().display()
    );
    eprintln!(
        "{} {args:?}: {} bytes SHA-256 {actual_hash:x}",
        input.file_name().unwrap().display(),
        actual.len()
    );
}

//! Load Game with one game file removed in turn: the refusal names that file.
//! Supplied-data witness; the game folders are copied or linked into scratch, never modified.
use super::*;
use openmt2001::fixtures::ScratchDirectory;
use std::path::Path;

/// `target` holds every entry of `source` except the file `omit` (relative
/// to `source`): copies where `copy`, links otherwise. The folders on the way
/// to the omitted file are real folders.
#[cfg(unix)]
fn rebuild_without(source: &Path, target: &Path, omit: &Path, copy: bool) {
    fs::create_dir_all(target).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let (from, to) = (entry.path(), target.join(&name));
        match omit.strip_prefix(&name) {
            Ok(rest) if rest.as_os_str().is_empty() => {}
            Ok(rest) => rebuild_without(&from, &to, rest, copy),
            Err(_) if copy && from.is_dir() => {
                rebuild_without(&from, &to, Path::new("\0absent"), copy)
            }
            Err(_) if copy => {
                fs::copy(&from, &to).unwrap();
            }
            Err(_) => std::os::unix::fs::symlink(&from, &to).unwrap(),
        }
    }
}

#[test]
#[cfg(unix)]
#[ignore = "requires supplied original files and a private original save"]
fn a_missing_game_file_is_named_by_the_load_refusal() {
    let scratch = ScratchDirectory::new("LOAD_MISSING_FILE");
    let save = openmt2001::fixtures::path("SAVE_ONE");
    let real = camera_producer_live_tests::inputs(scratch.0.join("profiles"));
    let installer = real.installer.clone();
    let scripts = real.maps.parent().unwrap().to_path_buf();
    let load = |inputs: &SceneInputs| {
        inputs
            .saved_preview_with_selection_joined(
                &save,
                fresh_city_camera().0,
                &mut SnapshotCache::default(),
                None,
                None,
            )
            .map(|_| ())
    };
    // Each case removes one file the loader reads, from the installed
    // content or from the script folder.
    let cases = [
        (false, "parameters/parameter.prm"),
        (false, "parameters/timetable.prm"),
        (false, "Standard/route_smalltable.bin"),
        (true, "DEFAULT/general.lua"),
        (true, "GAMESTART/hub.lua"),
    ];
    for (index, (in_scripts, file)) in cases.into_iter().enumerate() {
        let mut inputs = camera_producer_live_tests::inputs(scratch.0.join("profiles"));
        let farm = scratch.0.join(format!("case{index}"));
        let source = if in_scripts { &scripts } else { &installer };
        rebuild_without(source, &farm, Path::new(file), in_scripts);
        let inputs_mut = Arc::get_mut(&mut inputs).unwrap();
        if in_scripts {
            inputs_mut.maps = farm.join("MAPS");
        } else {
            inputs_mut.installer = farm.clone();
        }
        let Err(failure) = load(&inputs) else {
            panic!("{file} was removed, yet the save loaded");
        };
        let text = failure.to_string();
        // The file is named, from the game folder, with the cause.
        assert!(text.contains(file), "{file}: {text}");
        assert!(
            !text.contains(&farm.display().to_string()),
            "game folder prefix left in {text}"
        );
        assert!(text.contains("os error 2"), "{file}: {text}");
        // And the player's notice names it too.
        let line = crate::load::refusal::problem_line(&text);
        assert!(line.contains(file), "{file}: {line}");
    }
    // The same save with every file present still loads.
    assert!(load(&real).is_ok());
}

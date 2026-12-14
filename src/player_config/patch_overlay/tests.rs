use super::*;

fn inputs(root: &Path) -> GamePaths {
    let paths = super::super::discovery::tests::tree(root);
    fs::write(root.join("parameters/example.prm"), b"synthetic").unwrap();
    fs::write(root.join("scripts/DEFAULT/example.lua"), b"synthetic").unwrap();
    paths
}
fn patch(root: &Path) -> PathBuf {
    let path = root.join("patch.exe");
    crate::patch::tests::synthetic_patch(&path);
    path
}
#[test]
fn overlay_repairs_missing_files_and_keeps_sources_unchanged() {
    let scratch = crate::fixtures::ScratchDirectory::new("PATCH_OVERLAY");
    let source = inputs(&scratch.0.join("source"));
    fs::rename(&source.executable, source.assets.join("MC.EXE")).unwrap();
    fs::remove_file(source.language.join("tycoon.bin")).unwrap();
    let patch = patch(&scratch.0);
    let before = fs::read(&patch).unwrap();
    let plan = OverlayPlan::open(&source, &patch).unwrap();
    let mut done = Vec::new();
    let staged = plan
        .extract(
            &scratch.0.join("data"),
            |_| Ok(u64::MAX),
            |p| {
                assert_eq!(p.total_bytes, plan.total_bytes);
                done.push(p.completed_bytes);
                true
            },
        )
        .unwrap();
    staged.paths.validate().unwrap();
    assert_eq!(
        fs::read(&staged.paths.executable).unwrap(),
        crate::player_config::validation::tests::bytes("mc.exe")
    );
    assert_eq!(
        fs::read(staged.paths.language.join("tycoon.bin")).unwrap(),
        b"synthetic text"
    );
    assert!(!staged.paths.assets.join("EURO1").exists());
    assert!(!staged.paths.assets.join("support.dll").exists());
    assert!(done.windows(2).all(|p| p[0] <= p[1]));
    assert_eq!(done.last(), Some(&plan.total_bytes));
    assert_eq!(fs::read(&patch).unwrap(), before);
    assert_eq!(
        fs::read(source.assets.join("MC.EXE")).unwrap(),
        crate::player_config::validation::tests::bytes("mc.exe")
    );
    assert!(!source.language.join("tycoon.bin").exists());
}
#[test]
fn incomplete_regional_copy_keeps_its_language_when_patched() {
    let scratch = crate::fixtures::ScratchDirectory::new("PATCH_OVERLAY_LOCALE");
    let mut source = inputs(&scratch.0.join("source"));
    let regional = source.language.with_file_name("f");
    fs::rename(&source.language, &regional).unwrap();
    fs::remove_file(regional.join("tycoon.bin")).unwrap();
    source = super::super::discover(&source.assets, None).unwrap();
    assert_eq!(source.language, regional);
    let plan = OverlayPlan::open(&source, &patch(&scratch.0)).unwrap();
    let staged = plan
        .extract(&scratch.0.join("data"), |_| Ok(u64::MAX), |_| true)
        .unwrap();
    assert_eq!(
        fs::read(staged.paths.language.join("tycoon.bin")).unwrap(),
        b"synthetic edit"
    );
    assert!(!staged.paths.assets.join("language/usa").exists());
}
#[test]
fn no_space_cancellation_and_unpublished_drop_leave_no_overlay() {
    let scratch = crate::fixtures::ScratchDirectory::new("PATCH_OVERLAY");
    let source = inputs(&scratch.0.join("source"));
    let patch = patch(&scratch.0);
    let plan = OverlayPlan::open(&source, &patch).unwrap();
    let data = scratch.0.join("data");
    assert!(
        plan.extract(&data, |_| Ok(0), |_| panic!("must not copy"))
            .is_err()
    );
    assert!(!data.exists());
    for stop in [0, 100, plan.total_bytes - 1] {
        assert!(
            plan.extract(&data, |_| Ok(u64::MAX), |p| p.completed_bytes < stop)
                .is_err()
        );
        assert_eq!(fs::read_dir(&data).map(|r| r.count()).unwrap_or(0), 0);
    }
    let staged = plan.extract(&data, |_| Ok(u64::MAX), |_| true).unwrap();
    let output = staged.paths.assets.clone();
    drop(staged);
    assert!(!output.exists());
    assert_eq!(fs::read_dir(data).unwrap().count(), 0);
}
#[test]
fn a_patched_copy_is_marked_the_engines_and_incomplete_until_it_is_kept() {
    let scratch = crate::fixtures::ScratchDirectory::new("PATCH_OVERLAY");
    let source = inputs(&scratch.0.join("source"));
    let patch = patch(&scratch.0);
    let plan = OverlayPlan::open(&source, &patch).unwrap();
    let data = scratch.0.join("data");
    let staged = plan.extract(&data, |_| Ok(u64::MAX), |_| true).unwrap();
    let copy = staged.paths.assets.clone();
    let executable = staged.paths.executable.clone();
    let name = copy.file_name().unwrap().to_str().unwrap();
    // The marker, the unfinished flag and the generated name together are
    // what let a later setup clear this folder away; nothing else is.
    assert!(
        name.starts_with("patched-") && name.len() == "patched-".len() + 6,
        "{name}"
    );
    let marker = copy.join(crate::player_config::staging::MANAGED_MARKER);
    assert_eq!(fs::read(&marker).unwrap(), b"");
    assert!(copy.join(".incomplete").is_file());
    // Nothing of the source copy's own root is carried over with them.
    assert!(!copy.join("support.dll").exists());
    staged.retain();
    assert!(
        !copy.join(".incomplete").exists(),
        "still marked unfinished"
    );
    assert!(marker.is_file(), "the engine's marker went with the flag");
    assert!(executable.is_file());
}
#[test]
fn rejects_traversal_collisions_and_sources_inside_destination() {
    let scratch = crate::fixtures::ScratchDirectory::new("PATCH_OVERLAY");
    let source = inputs(&scratch.0.join("source"));
    let patch = patch(&scratch.0);
    let plan = OverlayPlan::open(&source, &patch).unwrap();
    assert!(
        plan.extract(&source.assets.join("output"), |_| Ok(u64::MAX), |_| true)
            .is_err()
    );
    for path in [
        "../outside",
        "/absolute",
        "CON",
        "bad:name",
        "dir/../../outside",
    ] {
        let mut files = BTreeMap::new();
        assert!(
            insert(
                &mut files,
                File {
                    source: patch.clone(),
                    target: path.into(),
                    bytes: 1,
                    patch: false
                },
                true
            )
            .is_err()
        );
    }
    let mut files = BTreeMap::new();
    insert(
        &mut files,
        File {
            source: patch.clone(),
            target: "parent/child".into(),
            bytes: 1,
            patch: false,
        },
        false,
    )
    .unwrap();
    assert!(
        insert(
            &mut files,
            File {
                source: patch,
                target: "PARENT".into(),
                bytes: 1,
                patch: true
            },
            true
        )
        .is_err()
    );
}
#[cfg(unix)]
#[test]
fn rejects_source_symlinks_and_destination_aliases() {
    let scratch = crate::fixtures::ScratchDirectory::new("PATCH_OVERLAY");
    let source = inputs(&scratch.0.join("source"));
    let patch = patch(&scratch.0);
    let alias = scratch.0.join("alias");
    std::os::unix::fs::symlink(&source.assets, &alias).unwrap();
    let plan = OverlayPlan::open(&source, &patch).unwrap();
    assert!(
        plan.extract(&alias.join("output"), |_| Ok(u64::MAX), |_| true)
            .is_err()
    );
    std::os::unix::fs::symlink(&patch, source.scene_root.join("link")).unwrap();
    assert!(OverlayPlan::open(&source, &patch).is_err());
}

#[test]
#[ignore = "requires PATCH12, PATCH13, PATCH14, INSTALLER, ARCHIVE_DIR, EXE and LANGUAGE private fixtures"]
fn original_patch_overlay_preserves_base_and_matches_every_selected_payload() {
    let source = GamePaths {
        assets: crate::fixtures::path("INSTALLER"),
        scene_root: crate::fixtures::path("ARCHIVE_DIR")
            .parent()
            .unwrap()
            .to_owned(),
        executable: crate::fixtures::path("EXE"),
        intro_map: crate::fixtures::path("INSTALLER").join("scripts/MAPS/intromap.lua"),
        language: crate::fixtures::path("LANGUAGE"),
    };
    for name in ["PATCH12", "PATCH13", "PATCH14"] {
        let patch = crate::fixtures::path(name);
        let before = disc::hash(&patch).unwrap();
        let scratch = crate::fixtures::ScratchDirectory::new("PATCH_OVERLAY_ORIGINAL");
        let plan = OverlayPlan::open(&source, &patch).unwrap();
        let staged = plan
            .extract(&scratch.0.join("data"), disc::available_space, |_| true)
            .unwrap();
        staged.paths.validate().unwrap();
        let selected = plan.patch.plan(selection(&plan.indices)).unwrap();
        let payload = scratch.0.join("expected");
        plan.patch
            .extract_to(&payload, selection(&plan.indices), |_| true)
            .unwrap();
        let mut compared = 0;
        for f in plan.files.values() {
            let expected = if f.patch {
                payload.join(&f.source)
            } else {
                f.source.clone()
            };
            assert_eq!(
                disc::hash(&staged.paths.assets.join(&f.target)).unwrap(),
                disc::hash(&expected).unwrap()
            );
            compared += 1;
        }
        assert_eq!(disc::hash(&patch).unwrap(), before);
        eprintln!(
            "{name}: verified {compared} overlay files and {} selected patch payload files",
            selected.files.len()
        );
    }
}

/// A base under its cabinet name (disc setup) or its installed name, with a
/// patch that writes into the installed `gamedata` folder.
fn overlaid(folder: &str, directory: &str, name: &str) {
    let scratch = crate::fixtures::ScratchDirectory::new("PATCH_OVERLAY_GAMEDATA");
    let root = scratch.0.join("source");
    let source = inputs(&root);
    if folder != "gamedata" {
        fs::rename(root.join("gamedata"), root.join(folder)).unwrap();
    }
    let patch = scratch.0.join("patch.exe");
    crate::patch::tests::synthetic_patch_adding(&patch, directory, name);
    let staged = OverlayPlan::open(&source, &patch)
        .unwrap()
        .extract(&scratch.0.join("data"), |_| Ok(u64::MAX), |_| true)
        .unwrap();
    staged.paths.validate().unwrap();
    let standard = staged.paths.assets.join("Standard");
    let added = standard
        .join(directory.trim_start_matches("gamedata\\"))
        .join(name);
    let expected = if name.eq_ignore_ascii_case("DeepRed.tga") {
        crate::player_config::validation::tests::bytes(name)
    } else {
        b"synthetic addition".to_vec()
    };
    assert_eq!(fs::read(added).unwrap(), expected);
    for kept in ["infogrames.mpg", "sound/high/spot_any_ui_lightclick.wav"] {
        assert_eq!(
            fs::read(standard.join(kept)).unwrap(),
            crate::player_config::validation::tests::bytes(kept)
        );
    }
    assert!(!staged.paths.assets.join("gamedata").exists());
}
#[test]
fn patch_gamedata_files_join_the_base_assets_under_either_name() {
    for folder in ["Standard", "gamedata"] {
        overlaid(folder, "gamedata\\BuildTextures", "added.tga");
        // The patch's copy replaces the base file of the same name.
        overlaid(folder, "gamedata\\Screens", "DeepRed.tga");
    }
}
#[test]
fn installed_files_replace_cabinet_files_when_a_source_holds_both() {
    let scratch = crate::fixtures::ScratchDirectory::new("PATCH_OVERLAY_BOTH");
    let root = scratch.0.join("source");
    let source = inputs(&root);
    fs::create_dir_all(root.join("Standard/screens")).unwrap();
    fs::write(root.join("Standard/screens/deepred.tga"), b"cabinet").unwrap();
    fs::write(root.join("Standard/cabinet.bin"), b"cabinet").unwrap();
    let staged = OverlayPlan::open(&source, &patch(&scratch.0))
        .unwrap()
        .extract(&scratch.0.join("data"), |_| Ok(u64::MAX), |_| true)
        .unwrap();
    let standard = staged.paths.assets.join("Standard");
    let read = |name: &str| fs::read(standard.content_join(name)).unwrap();
    assert_eq!(
        read("Screens/DeepRed.tga"),
        crate::player_config::validation::tests::bytes("DeepRed.tga")
    );
    assert_eq!(read("cabinet.bin"), b"cabinet");
}

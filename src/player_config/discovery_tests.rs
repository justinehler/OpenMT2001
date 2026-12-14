use super::*;

pub(in crate::player_config) fn tree(root: &Path) -> GamePaths {
    for directory in [
        "gamedata",
        "parameters",
        "scripts/DEFAULT",
        "language/usa",
        "max/BuildEditorModels",
    ] {
        fs::create_dir_all(root.join(directory)).unwrap();
    }
    for name in [
        "mc.exe",
        "scripts/MAPS/intromap.lua",
        "language/usa/tycoon.off",
        "language/usa/tycoon.bin",
        "language/usa/Warning.tga",
        "language/usa/loading.tga",
        "max/archive.DIR",
        "max/archive.bin",
        "max/BuildEditorModels/BuildFile.dat",
        "gamedata/Screens/DeepRed.tga",
        "gamedata/infogrames.mpg",
        "gamedata/fonts/tahoma12bldnoantip.tab",
        "gamedata/fonts/tahoma10bldnoantip.tab",
        "scripts/DEFAULT/general.lua",
        "scripts/DEFAULT/hub.lua",
        "gamedata/sound/high/spot_any_ui_lightclick.wav",
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, super::super::validation::tests::bytes(name)).unwrap();
    }
    // Setup also needs everything the engine reads at startup and city load.
    for item in super::super::content::engine_content() {
        let relative = item.path.replacen("Standard", "gamedata", 1);
        let path = root.join(&relative);
        if !path.exists() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, super::super::validation::tests::bytes(&relative)).unwrap();
        }
    }
    discover(root, None).unwrap()
}
#[test]
fn installed_folder_derives_all_paths_and_does_not_modify_sources() {
    let temp = tempfile::tempdir().unwrap();
    let paths = tree(temp.path());
    assert_eq!(paths.assets, fs::canonicalize(temp.path()).unwrap());
    assert_eq!(paths.scene_root, paths.assets.join("max"));
    assert_eq!(paths.executable, paths.assets.join("mc.exe"));
    assert_eq!(
        paths.intro_map,
        paths.assets.join("scripts/MAPS/intromap.lua")
    );
    assert_eq!(paths.language, paths.assets.join("language/usa"));
    paths.validate().unwrap();
    assert!(!temp.path().join("Standard").exists());
}
#[test]
fn all_supported_locale_codes_are_discoverable() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    tree(root);
    for code in languages() {
        let language = root.join("language").join(code);
        fs::create_dir_all(&language).unwrap();
        for name in ["tycoon.off", "tycoon.bin"] {
            fs::write(language.join(name), b"synthetic").unwrap();
        }
        assert_eq!(
            discover(root, Some(code)).unwrap().language,
            fs::canonicalize(language).unwrap()
        );
    }
    assert_eq!(languages().count(), 11);
    assert_eq!(
        discover(root, None).unwrap().language.file_name().unwrap(),
        "usa"
    );
}
#[test]
fn older_and_unrecognized_metadata_is_advisory_and_changes_notice_identity() {
    let temp = tempfile::tempdir().unwrap();
    let paths = tree(temp.path());
    paths.validate().unwrap();
    let first = version_notice(&paths).unwrap().unwrap();
    assert!(first.message.contains("Executable version: unrecognized"));
    // An unrecognised executable keeps the warning in the setup report.
    assert!(first.warning);
    assert!(first.content_differences.is_some());
    assert!(
        first
            .message
            .contains("fixes, text or map changes may be absent")
    );
    let mut different = fs::read(&paths.executable).unwrap();
    *different.last_mut().unwrap() ^= 1;
    fs::write(&paths.executable, different).unwrap();
    let second = version_notice(&paths).unwrap().unwrap();
    assert_ne!(first.fingerprint, second.fingerprint);
    // No hard hash gate: this tree remains structurally valid.
    paths.validate().unwrap();
}
#[test]
fn missing_file_error_names_the_exact_location() {
    let temp = tempfile::tempdir().unwrap();
    let paths = tree(temp.path());
    fs::remove_file(paths.scene_root.join("archive.bin")).unwrap();
    let error = paths.validate().unwrap_err();
    assert!(error.contains(&paths.scene_root.join("archive.bin").display().to_string()));
}
#[test]
fn sources_needing_extraction_get_specific_next_steps() {
    let temp = tempfile::tempdir().unwrap();
    assert!(
        discover(&temp.path().join("game.iso"), None)
            .unwrap_err()
            .contains("ISO disc image")
    );
    fs::create_dir(temp.path().join("monopoly tycoon")).unwrap();
    fs::write(temp.path().join("monopoly tycoon/data1.cab"), b"synthetic").unwrap();
    let error = discover(temp.path(), None).unwrap_err();
    assert!(error.contains("InstallShield"));
    assert!(error.contains("without running an installer"));
    fs::remove_dir_all(temp.path().join("monopoly tycoon")).unwrap();
    fs::create_dir(temp.path().join("Standard")).unwrap();
    assert!(
        discover(temp.path(), None)
            .unwrap_err()
            .contains("patch alone")
    );
}

#[test]
fn older_content_optional_loose_textures_are_not_setup_requirements() {
    let scratch = crate::fixtures::ScratchDirectory::new("OLDER_OPTIONAL_FILES");
    let paths = tree(&scratch.0);
    assert!(!scratch.0.join("gamedata/BuildTextures").exists());
    assert!(!scratch.0.join("scripts/MAPS/Multiplayer").exists());
    paths.validate().unwrap();
}
#[test]
fn an_install_with_differently_cased_names_is_discovered_and_valid() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("source");
    for name in [
        "MC.EXE",
        "GameData/SCREENS/deepred.TGA",
        "GameData/Infogrames.MPG",
        "GameData/Sound/HIGH/Spot_Any_UI_LightClick.WAV",
        "GameData/fonts/tahoma12bldnoantip.tab",
        "GameData/fonts/tahoma10bldnoantip.tab",
        "SCRIPTS/Default/general.lua",
        "Parameters/parameter.prm",
        "SCRIPTS/Default/hub.lua",
        "SCRIPTS/Maps/IntroMap.LUA",
        "Language/USA/Tycoon.OFF",
        "Language/USA/Tycoon.BIN",
        "Language/USA/WARNING.TGA",
        "Language/USA/Loading.TGA",
        "MAX/ARCHIVE.dir",
        "MAX/Archive.BIN",
        "MAX/buildeditormodels/buildfile.DAT",
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, super::super::validation::tests::bytes(name)).unwrap();
    }
    let paths = discover(&root, None).unwrap();
    paths.validate().unwrap();
    for path in [&paths.executable, &paths.intro_map, &paths.language] {
        assert!(path.exists(), "{}", path.display());
    }
}

#[test]
fn a_partial_gamedata_folder_beside_standard_is_read_as_one_folder() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    tree(root);
    fs::rename(root.join("gamedata"), root.join("Standard")).unwrap();
    fs::create_dir_all(root.join("gamedata/BuildTextures")).unwrap();
    fs::write(root.join("gamedata/BuildTextures/added.tga"), b"synthetic").unwrap();
    let paths = discover(root, None).unwrap();
    paths.validate().unwrap();
    // A required file may come from either name.
    fs::create_dir_all(root.join("gamedata/Screens")).unwrap();
    fs::rename(
        root.join("Standard/Screens/DeepRed.tga"),
        root.join("gamedata/Screens/DeepRed.tga"),
    )
    .unwrap();
    paths.validate().unwrap();
    // Missing from both: name the folder that should hold the complete set.
    fs::remove_file(root.join("gamedata/Screens/DeepRed.tga")).unwrap();
    let error = paths.validate().unwrap_err();
    let expected = paths.assets.join("Standard").join("Screens/DeepRed.tga");
    assert!(error.contains(&expected.display().to_string()), "{error}");
}

#[test]
fn an_extracted_copy_keeps_its_language_under_a_cabinet_group() {
    for group in ["US", "EURO1", "EURO2"] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        tree(root);
        let language = root.join(group).join("language/usa");
        fs::create_dir_all(language.parent().unwrap()).unwrap();
        fs::rename(root.join("language/usa"), &language).unwrap();
        let paths = discover(root, None).unwrap();
        assert_eq!(paths.language, fs::canonicalize(language).unwrap());
        paths.validate().unwrap();
    }
}

#[test]
fn source_failures_keep_diagnoses_and_explain_detected_version_support() {
    let temp = tempfile::tempdir().unwrap();
    let pieces = temp.path().join("pieces");
    fs::create_dir_all(pieces.join("Standard")).unwrap();
    let error = super::super::disc::detect(&pieces).err().unwrap().message;
    assert!(error.contains("installer or patch files"), "{error}");
    assert!(error.contains("not the full game"), "{error}");
    let paths = tree(&temp.path().join("source"));
    let source =
        super::super::setup_report::SourceSpec::inspect(&paths.assets, &paths, true).unwrap();
    let report = super::super::setup_report::SetupReport::inspect(source, &paths).unwrap();
    assert!(report.details().contains("Unrecognized version"));
    assert!(report.details().contains("1.0, 1.2, 1.3, 1.4"));
    fs::write(&paths.executable, []).unwrap();
    let error = paths.validate().unwrap_err();
    assert!(error.contains("Game version: unrecognized"), "{error}");
    assert!(error.contains("1.0, 1.2, 1.3, 1.4"), "{error}");
    let huge = temp.path().join("oversized.exe");
    fs::File::create(&huge)
        .unwrap()
        .set_len(64 * 1024 * 1024 + 1)
        .unwrap();
    assert!(digest(&huge).unwrap_err().contains("Re-copy"));
}

#[test]
fn only_a_recognised_complete_copy_is_an_ordinary_difference_from_1_4() {
    use super::is_ordinary_difference;
    for version in ["1.0", "1.2", "1.3", "1.4"] {
        assert!(is_ordinary_difference(version, 0), "{version}");
        // A script that is really missing is a problem for any version.
        assert!(!is_ordinary_difference(version, 1), "{version}");
    }
    assert!(!is_ordinary_difference("unrecognized", 0));
}

/// An installed copy in other languages only: no `usa` folder and no
/// legal-notice picture anywhere.
fn tree_without_american_english(root: &Path, codes: &[&str]) {
    tree(root);
    fs::remove_dir_all(root.join("language/usa")).unwrap();
    for code in codes {
        for name in ["tycoon.off", "tycoon.bin", "loading.tga"] {
            let relative = format!("language/{code}/{name}");
            let path = root.join(&relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, super::super::validation::tests::bytes(&relative)).unwrap();
        }
    }
}
#[test]
fn a_copy_in_several_languages_starts_in_english_unless_another_is_asked_for() {
    let temp = tempfile::tempdir().unwrap();
    tree_without_american_english(temp.path(), &["f", "gb", "hol"]);
    let code = |locale: Option<&str>| {
        let paths = discover(temp.path(), locale).unwrap();
        paths.language.file_name().unwrap().to_owned()
    };
    assert_eq!(code(None), "gb");
    assert_eq!(code(Some("hol")), "hol");
    // A language the copy lacks falls back to English, not to the first folder.
    assert_eq!(code(Some("swe")), "gb");
}
#[test]
fn only_american_english_shows_and_needs_the_legal_notice() {
    assert!(shows_warning(Path::new("anywhere/language/usa")));
    assert!(shows_warning(Path::new("US/language/USA")));
    for other in ["language/gb", "language/f", "language", ""] {
        assert!(!shows_warning(Path::new(other)), "{other}");
    }
    let temp = tempfile::tempdir().unwrap();
    tree_without_american_english(temp.path(), &["gb"]);
    let paths = discover(temp.path(), None).unwrap();
    paths.validate().unwrap();
    assert!(super::super::content::missing(&paths, false).is_empty());
    // The same copy in the language that shows the notice must have it.
    let american = tempfile::tempdir().unwrap();
    let paths = tree(american.path());
    fs::remove_file(paths.language.join("Warning.tga")).unwrap();
    assert!(paths.validate().unwrap_err().contains("Warning.tga"));
    assert_eq!(
        super::super::content::fatal_gaps(&paths),
        ["language/usa/Warning.tga"]
    );
}

use super::*;

/// Defaults to the ordinary private fixtures. To exercise another genuine
/// file set, supply all five HEADLESS_DAY_* fixture names below (manifest or
/// OPENMT2001_ prefixed environment variables). Requiring the complete group
/// prevents accidentally testing an older executable with newer scripts.
fn file_set() -> Paths {
    let keys = [
        "HEADLESS_DAY_ASSETS",
        "HEADLESS_DAY_SCENE_ROOT",
        "HEADLESS_DAY_EXE",
        "HEADLESS_DAY_SCRIPTS",
        "HEADLESS_DAY_LANGUAGE",
    ];
    let overrides = keys.map(openmt2001::fixtures::optional);
    if overrides.iter().all(Option::is_none) {
        return Paths::from_fixtures(None, None).unwrap();
    }
    assert!(
        overrides.iter().all(Option::is_some),
        "configure all {keys:?}"
    );
    let [installer, scene, executable, scripts, language] = overrides.map(Option::unwrap);
    Paths {
        installer,
        scene,
        executable,
        scripts,
        language,
    }
}

#[test]
#[ignore = "requires supplied original file set; fresh SCENARIO3 through a full day and midnight autosave"]
fn fresh_city_full_day_including_autosave() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("HEADLESS_FULL_DAY");
            let paths = file_set();
            let mut args = vec!["--scenario", "SCENARIO3", "--days", "1", "--every", "625"]
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            for (flag, path) in [
                ("--assets", &paths.installer),
                ("--scene-root", &paths.scene),
                ("--executable", &paths.executable),
                ("--scripts", &paths.scripts),
                ("--language", &paths.language),
            ] {
                args.extend([flag.to_owned(), path.to_str().unwrap().to_owned()]);
            }
            let mut options = Options::parse(args).unwrap();
            options.autosave_dir = Some(scratch.0.clone());
            let mut output = Vec::new();
            let end = run(&options, &mut output).unwrap();
            let report = String::from_utf8(output).unwrap();
            assert_eq!(end, End::Ticks, "{report}");
            assert!(report.contains("\"tick\":15000,"), "{report}");
            assert!(report.contains("\"autosave\":1,"), "{report}");
            let bytes = std::fs::read(scratch.0.join("autosave-1.sav")).unwrap();
            let saved = openmt2001::save::SaveFile::parse(&bytes).unwrap();
            let clock = saved.clock().unwrap();
            assert!(clock.timing[0] > 0 && clock.timing[0] < TICKS_PER_DAY);
            assert_eq!(clock.calendar[0], 0, "autosave must include midnight");
            assert_eq!(clock.timing[3], 0, "midnight resets the day ticks");
            assert!(clock.calendar[4] > 0, "a day must have completed");
            saved.cameras().unwrap();
            saved
                .validate_compatibility(
                    &openmt2001::pe::PeImage::parse(
                        &std::fs::read(&options.paths.executable).unwrap(),
                    )
                    .unwrap(),
                )
                .unwrap();
            println!(
                "SCENARIO3 medium completed 15000 ticks; autosave at {}",
                clock.timing[0]
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
#[ignore = "requires supplied complete 1.4 file set; starts and advances city without a window"]
fn capability_report_complete_v14_city_is_silent() {
    capability_city(false);
}
#[test]
#[ignore = "requires supplied 1.4 file set; removes only optional art from a scratch index"]
fn capability_report_missing_ambient_art_still_advances_city() {
    capability_city(true);
}
fn capability_city(missing_art: bool) {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            let scratch = openmt2001::fixtures::ScratchDirectory::new("CAPABILITY_CITY");
            let mut paths = Paths::from_fixtures(None, None).unwrap();
            if missing_art {
                let scene = scratch.0.join("scene");
                std::fs::create_dir_all(scene.join("BuildEditorModels")).unwrap();
                for relative in ["archive.bin", "BuildEditorModels/BuildFile.dat"] {
                    let source = paths.scene.join(relative);
                    let destination = scene.join(relative);
                    #[cfg(unix)]
                    std::os::unix::fs::symlink(&source, &destination).unwrap();
                    #[cfg(not(unix))]
                    std::fs::hard_link(&source, &destination)
                        .or_else(|_| std::fs::copy(&source, &destination).map(drop))
                        .unwrap();
                }
                let mut directory = std::fs::read(paths.scene.join("archive.DIR")).unwrap();
                let archive = std::fs::metadata(paths.scene.join("archive.bin")).unwrap();
                let index =
                    openmt2001::archive::ArchiveIndex::parse(&directory, archive.len()).unwrap();
                let name = index
                    .find(openmt2001::city_light_locators::PATH)
                    .unwrap()
                    .path
                    .as_bytes();
                let at = directory
                    .windows(name.len())
                    .position(|bytes| bytes == name)
                    .unwrap();
                directory[at] = b'x';
                std::fs::write(scene.join("archive.DIR"), directory).unwrap();
                paths.scene = scene;
            }
            let mut args = vec![
                "--scenario".to_owned(),
                "SCENARIO3".into(),
                "--ticks".into(),
                "25".into(),
            ];
            for (flag, path) in [
                ("--assets", &paths.installer),
                ("--scene-root", &paths.scene),
                ("--executable", &paths.executable),
                ("--scripts", &paths.scripts),
                ("--language", &paths.language),
            ] {
                args.extend([flag.into(), path.to_str().unwrap().into()]);
            }
            let options = Options::parse(args).unwrap();
            let mut output = Vec::new();
            assert_eq!(run(&options, &mut output).unwrap(), End::Ticks);
            let output = String::from_utf8(output).unwrap();
            assert!(output.contains("\"tick\":25,"), "city did not advance");
            assert!(
                output.ends_with("{\"end\":\"ticks\",\"ticks\":25}\n"),
                "{output}"
            );
            let (_, report) = split_capability_report(&output);
            assert_eq!(
                report.matches("\"state\":\"Missing\"").count(),
                usize::from(missing_art)
            );
            assert!(!report.contains("\"state\":\"Malformed\""));
            assert!(!report.contains("\"state\":\"Ambiguous\""));
            assert_eq!(
                report.matches("\"feature\":\"Ambient lights\"").count(),
                1,
                "{report}"
            );
            assert_eq!(
                report.contains(openmt2001::content_notice::AMBIENT_LIGHTS),
                missing_art,
                "{report}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

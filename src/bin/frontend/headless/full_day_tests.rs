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

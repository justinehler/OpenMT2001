//! Read the numeric assignments emitted by 4c2250, without running Lua.
use super::*;

pub(super) fn load(profiles: &Path, name: &str) -> Levels {
    load_with_diagnostic(profiles, name, |message| {
        eprintln!(
            "[Options] Original audio preferences: {message}; using defaults for affected values"
        );
    })
}

fn load_with_diagnostic(profiles: &Path, name: &str, diagnostic: impl FnOnce(&str)) -> Levels {
    match read(profiles, name) {
        Ok(Some(source)) => {
            let (levels, invalid) = parse(&source);
            if invalid {
                diagnostic("missing or invalid audio assignments");
            }
            levels
        }
        Ok(None) => Levels::default(),
        Err(error) => {
            diagnostic(&error);
            Levels::default()
        }
    }
}

fn read(profiles: &Path, name: &str) -> Result<Option<Vec<u8>>, String> {
    // Engine profile identities permit characters that cannot name an original
    // Windows directory. They must never become paths outside profiles/.
    if name.is_empty()
        || matches!(name, "." | "..")
        || name
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
    {
        return Ok(None);
    }
    let profiles = crate::transport_audio::original_case_path(profiles)?;
    let profile = crate::transport_audio::original_case_path(&profiles.join(name))?;
    let path = crate::transport_audio::original_case_path(&profile.join("settings.lua"))?;
    fs::read(&path)
        .map(Some)
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn parse(source: &[u8]) -> (Levels, bool) {
    let defaults = Levels::default();
    let mut levels = defaults;
    let mut invalid = false;
    let mut found = false;
    // Other saved fields can contain code-page text. Inspect only the two
    // audio identifiers; never execute unrelated assignments or Lua calls.
    for line in source.split(|&b| b == b'\n') {
        let line = String::from_utf8_lossy(line);
        let line = line.split("--").next().unwrap_or("").trim();
        let (key, value) = line.split_once('=').unwrap_or((line, ""));
        let (destination, default) = match key.trim() {
            "g_ProfileOptions.MusicVolume" => (&mut levels.music, defaults.music),
            "g_ProfileOptions.SoundVolume" => (&mut levels.effects, defaults.effects),
            _ => continue,
        };
        found = true;
        let value = value.trim().trim_end_matches(';').trim();
        // 4c1dd0 registers integer fields; 4c2250 writes them with %i.
        // The reader's integer setter (4d5460) truncates a Lua number toward
        // zero. Accept decimal/exponent spellings too, then validate its result.
        let level = value
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(f64::trunc)
            .filter(|value| (0. ..=100.).contains(value));
        if let Some(level) = level {
            *destination = level as u8;
        } else {
            *destination = default;
            invalid = true;
        }
    }
    (levels, invalid || !found)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_selected_profile_only_until_engine_options_exist_without_writing_originals() {
        let root = super::super::tests::test_root();
        let profiles = root.join("Original/Profiles");
        let alice = profiles.join("Alice");
        fs::create_dir_all(&alice).unwrap();
        let source = b"g_ProfileOptions.MusicVolume = 0\r\ng_ProfileOptions.SoundVolume = 25\r\n";
        let original = alice.join("Settings.lua");
        fs::write(&original, source).unwrap();
        let engine = profile_path(&root.join("Engine"), b"Alice");
        let imported = Snapshot::load_with_original(&engine, &profiles, "Alice").unwrap();
        assert_eq!(
            imported.audio,
            Levels {
                music: 0,
                effects: 25
            }
        );
        assert_eq!(imported.graphics, Snapshot::default().graphics);
        assert!(!engine.exists());
        assert_eq!(
            Snapshot::load_with_original(&engine, &profiles, "Bob").unwrap(),
            Snapshot::default()
        );
        assert_eq!(
            Snapshot::load_with_original(&engine, &profiles, "../Alice").unwrap(),
            Snapshot::default()
        );
        let mut changed = imported;
        changed.audio.effects = 47;
        changed.save(&engine).unwrap();
        fs::write(&original, b"g_ProfileOptions.SoundVolume = 99\n").unwrap();
        assert_eq!(
            Snapshot::load_with_original(&engine, &profiles, "Alice").unwrap(),
            changed
        );
        assert_eq!(
            fs::read(&original).unwrap(),
            b"g_ProfileOptions.SoundVolume = 99\n"
        );
        fs::write(&original, source).unwrap();
        fs::write(&engine, b"invalid engine options").unwrap();
        assert!(Snapshot::load_with_original(&engine, &profiles, "Alice").is_err());
        assert_eq!(fs::read(&original).unwrap(), source);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn accepts_writer_integers_and_truncates_float_and_exponent_forms() {
        for value in ["50", "+50", "50.0", "50.9", "5e1", "5.09e1"] {
            let (levels, invalid) = parse(format!(
                "g_ProfileOptions.MusicVolume = {value}; -- music\ng_ProfileOptions.SoundVolume = 25.9\n"
            ).as_bytes());
            assert_eq!(
                levels,
                Levels {
                    music: 50,
                    effects: 25
                }
            );
            assert!(!invalid, "{value}");
        }
    }

    #[test]
    fn bad_values_default_only_the_affected_key_and_do_not_stop_later_assignments() {
        for value in [
            "-1", "101", "256", "NaN", "inf", "1e999", "25 + 5", "garbage",
        ] {
            let (levels, invalid) = parse(format!(
                "g_ProfileOptions.MusicVolume = 17\ng_ProfileOptions.MusicVolume = {value}\ng_ProfileOptions.SoundVolume = 25\n"
            ).as_bytes());
            assert_eq!(
                levels,
                Levels {
                    music: Levels::default().music,
                    effects: 25
                }
            );
            assert!(invalid, "{value}");
        }
        assert_eq!(parse(b"garbage line"), (Levels::default(), true));
    }

    #[test]
    fn original_read_and_parse_failures_never_block_engine_options_and_report_once() {
        let root = super::super::tests::test_root();
        let profiles = root.join("Original/profiles");
        let alice = profiles.join("Alice");
        fs::create_dir_all(&alice).unwrap();
        let original = alice.join("settings.lua");
        let engine = profile_path(&root.join("Engine"), b"Alice");
        // A directory at the file path deterministically exercises an unreadable
        // input on all CI platforms without elevated rights or permission tricks.
        fs::create_dir(&original).unwrap();
        let mut messages = Vec::new();
        assert_eq!(
            load_with_diagnostic(&profiles, "Alice", |message| messages
                .push(message.to_owned())),
            Levels::default()
        );
        assert_eq!(messages.len(), 1);
        assert_eq!(
            Snapshot::load_with_original(&engine, &profiles, "Alice").unwrap(),
            Snapshot::default()
        );
        fs::remove_dir(&original).unwrap();
        for source in [
            "garbage line",
            "g_ProfileOptions.MusicVolume = 101\ng_ProfileOptions.SoundVolume = garbage\n",
        ] {
            fs::write(&original, source).unwrap();
            let mut messages = Vec::new();
            assert_eq!(
                load_with_diagnostic(&profiles, "Alice", |message| messages
                    .push(message.to_owned())),
                Levels::default()
            );
            assert_eq!(messages.len(), 1);
            assert_eq!(
                Snapshot::load_with_original(&engine, &profiles, "Alice").unwrap(),
                Snapshot::default()
            );
        }
        fs::write(
            &original,
            "g_ProfileOptions.MusicVolume = garbage\ng_ProfileOptions.SoundVolume = 25.9\n",
        )
        .unwrap();
        assert_eq!(
            Snapshot::load_with_original(&engine, &profiles, "Alice")
                .unwrap()
                .audio,
            Levels {
                music: Levels::default().music,
                effects: 25
            }
        );
        let broken_profiles = root.join("NotADirectory");
        fs::write(&broken_profiles, b"not a directory").unwrap();
        let mut messages = Vec::new();
        assert_eq!(
            load_with_diagnostic(&broken_profiles, "Alice", |message| messages
                .push(message.to_owned())),
            Levels::default()
        );
        assert_eq!(messages.len(), 1);
        assert_eq!(
            Snapshot::load_with_original(&engine, &broken_profiles, "Alice").unwrap(),
            Snapshot::default()
        );
        fs::remove_dir_all(root).unwrap();
    }
}

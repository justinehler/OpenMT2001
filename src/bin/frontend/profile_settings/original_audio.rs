//! Read the numeric assignments emitted by 4c2250, without running Lua.
use super::*;

pub(super) fn load(profiles: &Path, name: &str) -> Result<Levels, String> {
    // Engine profile identities permit characters that cannot name an original
    // Windows directory. They must never become paths outside profiles/.
    if name.is_empty()
        || matches!(name, "." | "..")
        || name
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
    {
        return Ok(Levels::default());
    }
    let profiles = match crate::transport_audio::original_case_path(profiles) {
        Ok(path) => path,
        Err(_) if !profiles.exists() => return Ok(Levels::default()),
        Err(error) => return Err(error),
    };
    let profile = profiles.join(name);
    let profile = match crate::transport_audio::original_case_path(&profile) {
        Ok(path) => path,
        Err(_) if !profile.exists() => return Ok(Levels::default()),
        Err(error) => return Err(error),
    };
    let path = profile.join("settings.lua");
    let path = match crate::transport_audio::original_case_path(&path) {
        Ok(path) => path,
        Err(_) if !path.exists() => return Ok(Levels::default()),
        Err(error) => return Err(error),
    };
    let source = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    parse(&source).map_err(|error| format!("{}: {error}", path.display()))
}

fn parse(source: &[u8]) -> Result<Levels, String> {
    let mut levels = Levels::default();
    // The saved file may contain code-page text in unrelated string fields.
    // Only ASCII identifiers and decimal integer assignments are interpreted.
    for line in source.split(|&b| b == b'\n') {
        let Ok(line) = std::str::from_utf8(line) else {
            continue;
        };
        let line = line.split("--").next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let destination = match key.trim() {
            "g_ProfileOptions.MusicVolume" => &mut levels.music,
            "g_ProfileOptions.SoundVolume" => &mut levels.effects,
            _ => continue,
        };
        let value = value.trim().trim_end_matches(';').trim();
        if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
            return Err("unsupported original audio assignment".into());
        }
        *destination = value
            .parse::<u8>()
            .ok()
            .filter(|&v| v <= 100)
            .ok_or("original audio level outside 0..100")?;
    }
    Ok(levels)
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
    fn accepts_numeric_saved_assignments_and_rejects_expressions_and_out_of_range_values() {
        assert_eq!(parse(b"-- g_ProfileOptions.MusicVolume = 99\ng_ProfileOptions.MusicVolume = 17; -- quiet\n").unwrap(), Levels { music: 17, ..Levels::default() });
        for value in ["-1", "101", "256", "25 + 5", "os.execute('anything')"] {
            assert!(parse(format!("g_ProfileOptions.SoundVolume = {value}").as_bytes()).is_err());
        }
    }
}

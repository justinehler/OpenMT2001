//! Engine-owned, typed per-profile Options storage. Original audio assignments
//! may seed a missing record; original settings are never executed or written.
#[path = "profile_settings/original_audio.rs"]
mod original_audio;
use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::settings_menu::{GameplayLevels, GraphicsLevels, Levels};

const MAGIC: &[u8; 8] = b"MTOPT001";
const LEGACY_LENGTH: usize = MAGIC.len() + 9;
const WATER_LENGTH: usize = LEGACY_LENGTH + 1;
const LENGTH: usize = WATER_LENGTH + 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub audio: Levels,
    pub graphics: GraphicsLevels,
    pub gameplay: GameplayLevels,
}

/// Match the reversible profile key used by V2 campaign progress, in a
/// separate V2-owned directory. A profile name cannot become a path segment.
pub fn profile_path(root: &Path, name: &[u8]) -> PathBuf {
    let progress = crate::campaign_store::profile_path(root, name);
    let key = progress.file_stem().expect("encoded campaign profile key");
    root.join("options").join(key).with_extension("bin")
}

impl Snapshot {
    /// 4c2620 applies the selected profile at activation. Import only where
    /// this engine has no preferences; corruption must not erase its choices.
    pub fn load_with_original(path: &Path, profiles: &Path, name: &str) -> Result<Self, String> {
        match fs::metadata(path) {
            Ok(_) => Self::load(path),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self {
                audio: original_audio::load(profiles, name),
                ..Self::default()
            }),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    }

    /// The options as the front end opens them. A file that cannot be read
    /// never ends the start: it is kept under another name, the standard
    /// options are used, and the second value is the notice that says so.
    pub fn load_or_keep(path: &Path, profiles: &Path, name: &str) -> (Self, Option<String>) {
        match Self::load_with_original(path, profiles, name) {
            Ok(snapshot) => (snapshot, None),
            Err(reason) => {
                eprintln!("Options {} cannot be used: {reason}", path.display());
                let kept = openmt2001::user_files::keep_or_block(path);
                let notice = openmt2001::user_files::player_file_damaged(
                    path,
                    "options",
                    "the standard options are used",
                    &kept,
                );
                (Self::default(), Some(notice))
            }
        }
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        if ![LEGACY_LENGTH, WATER_LENGTH, LENGTH].contains(&bytes.len())
            || &bytes[..MAGIC.len()] != MAGIC
        {
            return Err(format!("{}: unsupported V2 Options file", path.display()));
        }
        // Existing nine-field profiles inherit the original enabled default.
        let water_effects = bytes.get(LEGACY_LENGTH).copied().unwrap_or(1);
        let halos = bytes.get(WATER_LENGTH).copied().unwrap_or(1);
        let fields = &bytes[MAGIC.len()..LEGACY_LENGTH];
        let [
            music,
            effects,
            detail,
            filtering,
            distance,
            auto,
            invert,
            cursor,
            sensitivity,
        ]: [u8; 9] = fields.try_into().unwrap();
        if halos > 1
            || water_effects > 1
            || music > 100
            || effects > 100
            || detail > 2
            || filtering > 1
            || distance > 100
            || auto > 1
            || invert > 1
            || cursor > 1
            || sensitivity > 100
        {
            return Err(format!("{}: invalid V2 Options value", path.display()));
        }
        Ok(Self {
            audio: Levels { music, effects },
            graphics: GraphicsLevels {
                water_effects: water_effects != 0,
                halos: halos != 0,
                detail,
                filtering,
                distance,
            },
            gameplay: GameplayLevels {
                auto_rotate: auto != 0,
                invert_vertical: invert != 0,
                hardware_cursor: cursor != 0,
                mouse_sensitivity: sensitivity,
            },
        })
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        openmt2001::user_files::check_writable(path)?;
        let fields = [
            self.audio.music,
            self.audio.effects,
            self.graphics.detail,
            self.graphics.filtering,
            self.graphics.distance,
            u8::from(self.gameplay.auto_rotate),
            u8::from(self.gameplay.invert_vertical),
            u8::from(self.gameplay.hardware_cursor),
            self.gameplay.mouse_sensitivity,
            u8::from(self.graphics.water_effects),
            u8::from(self.graphics.halos),
        ];
        if fields[0] > 100
            || fields[1] > 100
            || fields[2] > 2
            || fields[3] > 1
            || fields[4] > 100
            || fields[8] > 100
        {
            return Err("invalid V2 Options snapshot".into());
        }
        let parent = path
            .parent()
            .ok_or("Options file has no parent directory")?;
        openmt2001::durable_write::create_directories(parent)
            .map_err(|error| format!("{}: {error}", parent.display()))?;
        let mut bytes = Vec::with_capacity(LENGTH);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&fields);
        openmt2001::durable_write::write(path, &bytes)
            .map_err(|error| format!("{}: {error}", path.display()))
    }
}

/// Session text is independent of the copyable audio/graphics snapshot, as
/// are the preferred token and board. Keep it beside this profile's saves so
/// ordinary Options writes cannot replace a session edit with stale state.
pub fn session_name_path(profile_directory: &Path) -> PathBuf {
    profile_directory.join("session-name.bin")
}

pub fn load_session_name(path: &Path, default: &[u8]) -> Result<Vec<u8>, String> {
    let name = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(default.to_vec()),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    validate_session_name(&name)?;
    Ok(name)
}

/// The saved session name as Skirmish or Multiplayer opens it. A damaged or
/// unreadable file never blocks setup: it is kept under another name, the
/// player's name is used instead, and the second value is the notice that
/// says so.
pub fn load_session_name_or_keep(path: &Path, default: &[u8]) -> (Vec<u8>, Option<String>) {
    match load_session_name(path, default) {
        Ok(name) => (name, None),
        Err(reason) => {
            eprintln!("Session name {} cannot be used: {reason}", path.display());
            let kept = openmt2001::user_files::keep_or_block(path);
            let notice = openmt2001::user_files::player_file_damaged(
                path,
                "session name",
                "your player name is used",
                &kept,
            );
            (default.to_vec(), Some(notice))
        }
    }
}

fn validate_session_name(name: &[u8]) -> Result<(), String> {
    if name.len() > crate::ui::text_field::HARD_CAP || name.iter().any(|&byte| byte < 32) {
        return Err("invalid V2 session name".into());
    }
    Ok(())
}

pub fn save_session_name(path: &Path, name: &[u8]) -> Result<(), String> {
    validate_session_name(name)?;
    openmt2001::user_files::check_writable(path)?;
    let parent = path
        .parent()
        .ok_or("Session file has no parent directory")?;
    openmt2001::durable_write::create_directories(parent)
        .map_err(|error| format!("{}: {error}", parent.display()))?;
    openmt2001::durable_write::write(path, name)
        .map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn test_root() -> openmt2001::fixtures::ScratchDirectory {
        // Keep each test isolated and leave cleanup to the owner: on Windows,
        // a transient external handle can make immediate removal fail (#435).
        openmt2001::fixtures::ScratchDirectory::new("TEST_SCRATCH")
    }

    #[test]
    fn damaged_options_are_kept_and_the_standard_options_used() {
        let root = test_root();
        let path = profile_path(&root.0, b"Ann");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let good = Snapshot {
            audio: Levels {
                music: 11,
                effects: 22,
            },
            ..Snapshot::default()
        };
        good.save(&path).unwrap();
        let sound = fs::read(&path).unwrap();
        let mut flipped = sound.clone();
        flipped[10] = 250;
        for (what, bytes) in [
            ("garbage", vec![9u8, 8, 7, 200, 0, 1]),
            ("empty", Vec::new()),
            ("truncated", sound[..sound.len() - 4].to_vec()),
            ("out of range", flipped),
        ] {
            fs::write(&path, &bytes).unwrap();
            let (snapshot, notice) = Snapshot::load_or_keep(&path, &root.0, "Ann");
            assert_eq!(snapshot, Snapshot::default(), "{what}");
            let notice = notice.unwrap_or_else(|| panic!("{what}: no notice"));
            assert!(notice.contains("options file"), "{what}: {notice}");
            assert!(notice.contains(".damaged"), "{what}: {notice}");
            assert!(
                notice.contains("standard options are used"),
                "{what}: {notice}"
            );
            assert!(notice.is_ascii() && notice.len() < 400, "{what}: {notice}");
            assert!(!path.exists(), "{what}");
            let moved = path.with_file_name(format!(
                "{}.damaged",
                path.file_name().unwrap().to_string_lossy()
            ));
            assert_eq!(fs::read(&moved).unwrap(), bytes, "{what}");
            fs::remove_file(moved).unwrap();
        }
        // A good file is read as it is, with nothing said.
        good.save(&path).unwrap();
        let (snapshot, notice) = Snapshot::load_or_keep(&path, &root.0, "Ann");
        assert_eq!(snapshot, good);
        assert!(notice.is_none());
    }

    #[test]
    fn damaged_session_name_is_kept_and_player_name_is_used() {
        let root = test_root();
        let path = session_name_path(&root.0);
        for (what, bytes) in [
            ("control byte", b"Bad\x00Name".to_vec()),
            ("newline", b"Bad\nName".to_vec()),
            ("oversized", vec![b'x'; crate::ui::text_field::HARD_CAP + 1]),
        ] {
            fs::write(&path, &bytes).unwrap();
            let (name, notice) = load_session_name_or_keep(&path, b"Ann");
            assert_eq!(name, b"Ann", "{what}");
            let notice = notice.unwrap_or_else(|| panic!("{what}: no notice"));
            assert!(notice.contains("session name file"), "{what}: {notice}");
            assert!(notice.contains(".damaged"), "{what}: {notice}");
            assert!(
                notice.contains("your player name is used"),
                "{what}: {notice}"
            );
            assert!(notice.is_ascii() && notice.len() < 400, "{what}: {notice}");
            assert!(!path.exists(), "{what}");
            let moved = path.with_file_name("session-name.bin.damaged");
            assert_eq!(fs::read(&moved).unwrap(), bytes, "{what}");
            fs::remove_file(moved).unwrap();
        }
        // A directory in place of session-name.bin is moved aside without blocking setup.
        fs::create_dir(&path).unwrap();
        let (name, notice) = load_session_name_or_keep(&path, b"Ann");
        assert_eq!(name, b"Ann");
        assert!(notice.is_some());
        assert!(!path.exists());
        fs::remove_dir(path.with_file_name("session-name.bin.damaged")).unwrap();
        // A valid session name loads silently.
        save_session_name(&path, b"Custom Room").unwrap();
        assert_eq!(
            load_session_name_or_keep(&path, b"Ann"),
            (b"Custom Room".to_vec(), None)
        );
    }

    #[test]
    fn options_round_trip_and_profile_isolation() {
        let scratch = test_root();
        let root = scratch.0.clone();
        let alice = profile_path(&root, b"Alice / Test");
        let bob = profile_path(&root, b"Bob");
        assert_ne!(alice, bob);
        assert!(alice.starts_with(root.join("options")));
        assert_eq!(Snapshot::load(&alice).unwrap(), Snapshot::default());
        let saved = Snapshot {
            audio: Levels {
                music: 17,
                effects: 91,
            },
            graphics: GraphicsLevels {
                water_effects: false,
                halos: false,
                detail: 0,
                filtering: 0,
                distance: 42,
            },
            gameplay: GameplayLevels {
                auto_rotate: false,
                invert_vertical: true,
                hardware_cursor: true,
                mouse_sensitivity: 73,
            },
        };
        saved.save(&alice).unwrap();
        assert_eq!(Snapshot::load(&alice).unwrap(), saved);
        let mut revised = saved;
        revised.audio.music = 64;
        revised.save(&alice).unwrap();
        assert_eq!(Snapshot::load(&alice).unwrap(), revised);
        assert_eq!(Snapshot::load(&bob).unwrap(), Snapshot::default());
        Snapshot::default().save(&bob).unwrap();
        assert_eq!(Snapshot::load(&alice).unwrap(), revised);
    }

    #[test]
    fn legacy_options_enable_water_effects() {
        let scratch = test_root();
        let root = scratch.0.clone();
        let path = profile_path(&root, b"Legacy");
        Snapshot::default().save(&path).unwrap();
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, &bytes[..LEGACY_LENGTH]).unwrap();
        assert!(Snapshot::load(&path).unwrap().graphics.water_effects);
        assert!(Snapshot::load(&path).unwrap().graphics.halos);
        fs::write(&path, &bytes[..WATER_LENGTH]).unwrap();
        assert!(Snapshot::load(&path).unwrap().graphics.halos);
        let mut invalid = bytes;
        invalid[LEGACY_LENGTH] = 2;
        fs::write(&path, invalid).unwrap();
        assert!(Snapshot::load(&path).is_err());
    }

    #[test]
    fn rejects_truncated_or_invalid_option_bytes() {
        let scratch = test_root();
        let root = scratch.0.clone();
        let path = profile_path(&root, b"Malformed");
        Snapshot::default().save(&path).unwrap();
        let mut bytes = fs::read(&path).unwrap();
        bytes[MAGIC.len() + 2] = 3;
        fs::write(&path, &bytes).unwrap();
        assert!(
            Snapshot::load(&path)
                .unwrap_err()
                .contains("invalid V2 Options value")
        );
        fs::write(&path, &bytes[..8]).unwrap();
        assert!(
            Snapshot::load(&path)
                .unwrap_err()
                .contains("unsupported V2 Options file")
        );
    }

    #[test]
    fn failed_temporary_write_preserves_published_snapshot() {
        let scratch = test_root();
        let root = scratch.0.clone();
        let path = profile_path(&root, b"Keep");
        let published = Snapshot::default();
        published.save(&path).unwrap();
        let published_bytes = fs::read(&path).unwrap();
        let temporary = path.parent().unwrap().join(".openmt-write.tmp");
        fs::create_dir(&temporary).unwrap();
        let mut changed = published;
        changed.audio.effects = 12;
        let error = changed.save(&path).unwrap_err();
        assert!(error.starts_with(&format!("{}: ", path.display())));
        assert!(temporary.is_dir());
        assert_eq!(fs::read(&path).unwrap(), published_bytes);
        assert_eq!(Snapshot::load(&path).unwrap(), published);
    }
}

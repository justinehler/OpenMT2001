//! Version-1 `engine` extension in the shared per-user config.
//! Startup is read-only. A changed F10 visit saves a complete snapshot while
//! preserving the legacy file, game paths and unknown JSON fields.
use super::{Preset, RenderSettings};
use openmt2001::player_config::Config;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// Selected once at startup and retained by F10. Isolated launches never even
/// locate the global config, including when it is corrupt or inaccessible.
#[derive(Clone)]
pub enum Store {
    Profile(PathBuf),
    Shared {
        profile_root: PathBuf,
        config_path: Result<PathBuf, String>,
    },
}

impl Store {
    pub fn for_launch(
        profile_root: &Path,
        explicit_profile: bool,
        paths: &[(String, PathBuf)],
        locate: impl FnOnce() -> Result<PathBuf, String>,
    ) -> Self {
        let complete_paths = [
            "--assets",
            "--scene-root",
            "--executable",
            "--intro-map",
            "--language",
        ]
        .iter()
        .all(|flag| paths.iter().any(|(key, _)| key == flag));
        if explicit_profile || complete_paths {
            Self::Profile(profile_root.into())
        } else {
            Self::Shared {
                profile_root: profile_root.into(),
                config_path: locate(),
            }
        }
    }

    pub fn load(&self) -> RenderSettings {
        match self {
            Self::Profile(root) => RenderSettings::load(root),
            Self::Shared {
                profile_root,
                config_path,
            } => {
                let loaded = config_path
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|path| load(profile_root, path));
                loaded.unwrap_or_else(|error| {
                    eprintln!(
                        "Engine settings: {error}; using profile engine.ini / Original defaults"
                    );
                    RenderSettings::load(profile_root)
                })
            }
        }
    }

    pub fn save(&self, settings: &RenderSettings) -> Result<(), String> {
        match self {
            Self::Profile(root) => settings
                .save(root)
                .map_err(|e| format!("Could not save profile engine.ini: {e}")),
            Self::Shared { config_path, .. } => {
                let path = config_path.as_ref().map_err(Clone::clone)?;
                save(path, settings)
            }
        }
    }
}

pub fn parse_window_size(value: &str) -> Result<Option<(u32, u32)>, String> {
    if value == "auto" {
        return Ok(None);
    }
    value
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .filter(|&(w, h)| w > 0 && h > 0)
        .map(Some)
        .ok_or_else(|| "Window size must be auto or WIDTHxHEIGHT with positive dimensions".into())
}

pub fn window_size_text(size: Option<(u32, u32)>) -> String {
    size.map_or_else(|| "auto".into(), |(w, h)| format!("{w}x{h}"))
}

fn engine(config: &Config) -> Result<Map<String, Value>, String> {
    match config.extensions.get("engine") {
        None => Ok(Map::new()),
        Some(Value::Object(fields)) => Ok(fields.clone()),
        Some(_) => {
            Err("Configuration engine section must be an object; file left unchanged".into())
        }
    }
}

/// CLI is applied by the caller after JSON > legacy > Original resolution.
/// A JSON preset chooses its render baseline before explicit JSON fields.
pub fn load(profile_root: &Path, config_path: &Path) -> Result<RenderSettings, String> {
    let config = Config::load(config_path)?;
    let fields = engine(&config)?;
    apply_fields(RenderSettings::load(profile_root), &fields)
}

fn apply_fields(
    mut settings: RenderSettings,
    fields: &Map<String, Value>,
) -> Result<RenderSettings, String> {
    if let Some(preset) = fields.get("preset") {
        let preset = preset
            .as_str()
            .and_then(Preset::parse)
            .ok_or("Invalid engine preset in configuration; file left unchanged")?;
        settings = settings.with_preset_preserving_host_prefs(preset);
    }
    let preset = settings.preset;
    for (key, _) in RenderSettings::original().values() {
        if let Some(value) = fields.get(key) {
            // Text values share exactly the existing --render/INI vocabulary.
            let value = value.as_str().ok_or_else(|| {
                format!("Engine setting {key} must be a string; file left unchanged")
            })?;
            settings.set(key, value)?;
        }
    }
    settings.preset = preset;
    Ok(settings)
}

pub fn save(config_path: &Path, settings: &RenderSettings) -> Result<(), String> {
    // Re-read at save time: setup may have updated paths since F10 opened.
    // Refuse corrupt/future configurations instead of replacing them.
    let mut config = Config::load(config_path)?;
    let mut fields = engine(&config)?;
    apply_fields(RenderSettings::original(), &fields)?;
    fields.insert("preset".into(), Value::String(settings.preset.to_string()));
    for (key, value) in settings.values() {
        fields.insert(key.into(), Value::String(value));
    }
    config
        .extensions
        .insert("engine".into(), Value::Object(fields));
    config.save(config_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_settings::{EnginePage, PresentFilter, WindowMode};
    use std::fs;

    fn shared_store(path: &Path) -> Store {
        Store::Shared {
            profile_root: path.parent().unwrap().into(),
            config_path: Ok(path.into()),
        }
    }

    #[test]
    fn isolated_launches_never_locate_or_modify_global_enhanced_preferences() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-isolated");
        let global = scratch.0.join("global/config.json");
        save(&global, &RenderSettings::enhanced()).unwrap();
        let before = fs::read(&global).unwrap();
        let flags = [
            "--assets",
            "--scene-root",
            "--executable",
            "--intro-map",
            "--language",
        ]
        .map(|key| (key.to_owned(), scratch.0.join("synthetic")));
        for (index, explicit_profile, paths) in [(0, true, &flags[..0]), (1, false, &flags[..])] {
            let profile = scratch.0.join(format!("profile{index}"));
            let store = Store::for_launch(&profile, explicit_profile, paths, || {
                panic!("isolated launch must not locate or read global config")
            });
            assert_eq!(store.load(), RenderSettings::original());
            let mut page = EnginePage::new(store.load());
            page.open();
            page.cycle(1);
            page.close_with_store(&store).unwrap();
            assert_eq!(RenderSettings::load(&profile), RenderSettings::enhanced());
            assert_eq!(fs::read(&global).unwrap(), before);
            assert!(!profile.join("config.json").exists());
        }
        // Partial flags still use shared preferences; five duplicate flags are
        // not a complete set of the five independent path overrides.
        for paths in [flags[..1].to_vec(), vec![flags[0].clone(); 5]] {
            let store = Store::for_launch(&scratch.0, false, &paths, || Ok(global.clone()));
            assert_eq!(store.load(), RenderSettings::enhanced());
        }
    }

    #[test]
    fn bad_shared_config_falls_back_without_overwriting_and_missing_location_is_nonfatal() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-fallback");
        let profile = scratch.0.join("profile");
        fs::create_dir(&profile).unwrap();
        let global = scratch.0.join("config.json");
        let store = Store::for_launch(&profile, false, &[], || Ok(global.clone()));
        for text in [
            "bad json",
            r#"{"version":99}"#,
            r#"{"version":1,"engine":{"msaa":"invalid"}}"#,
        ] {
            fs::write(&global, text).unwrap();
            assert_eq!(store.load(), RenderSettings::original());
            assert!(store.save(&RenderSettings::enhanced()).is_err());
            assert_eq!(fs::read_to_string(&global).unwrap(), text);
            let mut effective = store.load();
            effective.apply_cli(Some("enhanced"), &[]);
            assert_eq!(effective, RenderSettings::enhanced());
        }
        fs::write(profile.join("engine.ini"), "msaa=2").unwrap();
        assert_eq!(store.load().msaa, 2);
        fs::remove_file(&global).unwrap();
        fs::create_dir(&global).unwrap(); // reliably unreadable as a JSON file on all CI hosts
        assert_eq!(store.load().msaa, 2);
        assert!(store.save(&RenderSettings::enhanced()).is_err());
        assert!(global.is_dir());
        let unavailable =
            Store::for_launch(&profile, false, &[], || Err("No config directory".into()));
        assert_eq!(unavailable.load().msaa, 2);
        assert!(unavailable.save(&RenderSettings::enhanced()).is_err());
    }

    #[test]
    fn normal_no_flag_page_saves_shared_config_and_keeps_legacy_unchanged() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-normal-launch");
        let profile = scratch.0.join("profile");
        fs::create_dir(&profile).unwrap();
        let legacy = "# synthetic legacy settings\npreset=original\n";
        fs::write(profile.join("engine.ini"), legacy).unwrap();
        let path = scratch.0.join("global/config.json");
        let store = Store::for_launch(&profile, false, &[], || Ok(path.clone()));
        let mut page = EnginePage::new(store.load());
        page.open();
        page.cycle(1);
        page.close_with_store(&store).unwrap();
        assert_eq!(store.load(), RenderSettings::enhanced());
        assert!(path.is_file());
        assert_eq!(
            fs::read_to_string(profile.join("engine.ini")).unwrap(),
            legacy
        );
    }

    #[test]
    fn skip_splash_defaults_off_and_round_trips_through_both_stores() {
        assert!(!RenderSettings::original().skip_splash);
        assert!(!RenderSettings::enhanced().skip_splash);
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-skip-splash");
        let profile = scratch.0.join("profile");
        fs::create_dir(&profile).unwrap();
        let path = scratch.0.join("global/config.json");

        // Shared config.json: off writes nothing special, on survives a reload
        // and a preset change keeps it, because it is a host preference.
        let shared = Store::for_launch(&profile, false, &[], || Ok(path.clone()));
        let mut settings = shared.load();
        assert!(!settings.skip_splash);
        settings.skip_splash = true;
        shared.save(&settings).unwrap();
        let reloaded = shared.load();
        assert!(reloaded.skip_splash);
        assert_eq!(reloaded.preset, Preset::Original);
        let enhanced = reloaded.with_preset_preserving_host_prefs(Preset::Enhanced);
        assert!(enhanced.skip_splash);
        shared.save(&enhanced).unwrap();
        assert!(shared.load().skip_splash);
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .contains("\"skip_splash\": \"true\""),
            "the key is stored like every other engine setting"
        );
        let mut off = shared.load();
        off.skip_splash = false;
        shared.save(&off).unwrap();
        assert!(!shared.load().skip_splash);

        // Profile engine.ini (isolated launches) round-trips it too, and an
        // otherwise untouched Original profile is not an empty file any more.
        let isolated = Store::Profile(profile.clone());
        let mut settings = RenderSettings::original();
        settings.skip_splash = true;
        isolated.save(&settings).unwrap();
        assert_eq!(isolated.load(), settings);
        assert!(isolated.load().skip_splash);
        isolated.save(&RenderSettings::original()).unwrap();
        assert!(!isolated.load().skip_splash);
        assert!(!profile.join("engine.ini").exists());

        // A bad value resets only this field and the CLI can still override.
        let mut warnings = Vec::new();
        let parsed = RenderSettings::parse_with_warning("skip_splash = maybe\nmsaa = 2", |w| {
            warnings.push(w)
        });
        assert_eq!(warnings.len(), 1);
        assert!(!parsed.skip_splash);
        assert_eq!(parsed.msaa, 2);
        let mut cli = RenderSettings::original();
        cli.apply_cli(None, &["skip_splash=true".into()]);
        assert!(cli.skip_splash);
        assert_eq!(cli.preset, Preset::Original);
    }

    #[test]
    fn precedence_legacy_json_preset_and_temporary_cli() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-precedence");
        let root = &scratch.0;
        let path = root.join("config.json");
        assert_eq!(load(root, &path).unwrap(), RenderSettings::original());
        assert!(!path.exists());
        let legacy = "preset=enhanced\nmsaa=8\npresent_filter=nearest\n";
        fs::write(root.join("engine.ini"), legacy).unwrap();
        assert_eq!(load(root, &path).unwrap(), RenderSettings::parse(legacy));
        fs::write(&path, r#"{"version":1,"engine":{"msaa":"2","window_size":"1280x720","window_mode":"borderless"}}"#).unwrap();
        let saved = load(root, &path).unwrap();
        assert_eq!(saved.msaa, 2);
        assert_eq!(saved.anisotropy, 16);
        assert_eq!(saved.present_filter, PresentFilter::Nearest);
        assert_eq!(saved.window_size, Some((1280, 720)));
        let mut effective = saved.clone();
        effective.apply_cli(Some("original"), &["msaa=4".into(), "msaa=8".into()]);
        assert_eq!(effective.msaa, 8);
        assert_eq!(effective.anisotropy, 1);
        assert_eq!(effective.window_mode, WindowMode::Borderless);
        assert_eq!(effective.window_size, saved.window_size);
        // An unchanged visit saves the stored snapshot, never the CLI overrides.
        let before = fs::read(&path).unwrap();
        let mut page = EnginePage::new(saved);
        page.open();
        page.close_with_store(&shared_store(&path)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::write(
            &path,
            r#"{"version":1,"engine":{"preset":"original","msaa":"2"}}"#,
        )
        .unwrap();
        let reset = load(root, &path).unwrap();
        assert_eq!(reset.msaa, 2);
        assert_eq!(reset.anisotropy, 1);
        assert_eq!(reset.present_filter, PresentFilter::Linear);
        assert_eq!(fs::read_to_string(root.join("engine.ini")).unwrap(), legacy);
    }

    #[test]
    fn changed_visit_migrates_snapshot_and_preserves_paths_unknowns_and_legacy() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-migration");
        let root = &scratch.0;
        let path = root.join("config.json");
        let legacy = "# player comment\npreset=enhanced\nmsaa=8\n";
        fs::write(root.join("engine.ini"), legacy).unwrap();
        fs::write(root.join("MTOPT001"), b"synthetic original options").unwrap();
        let mut page = EnginePage::new(load(root, &path).unwrap());
        page.open();
        page.close_with_store(&shared_store(&path)).unwrap();
        assert!(!path.exists());
        page.open();
        page.selected = 2;
        page.cycle(-1);
        // Simulate path setup changing the file while F10 is open.
        let mut config = Config::parse(r#"{"version":1,"future":{"values":[1,true]},"engine":{"future_quality":{"enabled":true}}}"#).unwrap();
        config.game = Some(openmt2001::player_config::GamePaths::default());
        config.save(&path).unwrap();
        page.close_with_store(&shared_store(&path)).unwrap();
        let stored = Config::load(&path).unwrap();
        assert_eq!(stored.game, config.game);
        assert_eq!(stored.extensions["future"], config.extensions["future"]);
        assert_eq!(
            stored.extensions["engine"]["future_quality"],
            config.extensions["engine"]["future_quality"]
        );
        assert_eq!(load(root, &path).unwrap(), page.settings);
        assert_eq!(fs::read_to_string(root.join("engine.ini")).unwrap(), legacy);
        assert_eq!(
            fs::read(root.join("MTOPT001")).unwrap(),
            b"synthetic original options"
        );
        fs::write(root.join("engine.ini"), "preset=original").unwrap();
        assert_eq!(load(root, &path).unwrap(), page.settings);
        // Resetting Original writes an explicit snapshot; legacy cannot reappear.
        page.open();
        page.selected = 0;
        page.cycle(1);
        assert_eq!(page.settings, RenderSettings::original());
        page.close_with_store(&shared_store(&path)).unwrap();
        fs::write(root.join("engine.ini"), legacy).unwrap();
        assert_eq!(load(root, &path).unwrap(), RenderSettings::original());
        assert_eq!(
            fs::read_dir(root)
                .unwrap()
                .filter(|e| e.as_ref().unwrap().file_name() != ".openmt-write.lock")
                .count(),
            3
        );
    }

    #[test]
    fn corrupt_or_future_files_are_never_overwritten_and_edits_can_retry() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-corrupt");
        let root = &scratch.0;
        let path = root.join("config.json");
        for text in [
            "not json",
            r#"{"version":2}"#,
            r#"{"version":1,"engine":[]}"#,
            r#"{"version":1,"engine":{"msaa":4}}"#,
            r#"{"version":1,"engine":{"msaa":"3"}}"#,
            r#"{"version":1,"engine":{"preset":"ultra"}}"#,
            r#"{"version":1,"engine":{"window_size":"0x720"}}"#,
            r#"{"version":1,"engine":{"window_mode":"exclusive"}}"#,
        ] {
            fs::write(&path, text).unwrap();
            assert!(load(root, &path).is_err(), "{text}");
            let mut page = EnginePage::new(RenderSettings::original());
            page.open();
            page.cycle(1);
            assert!(
                page.close_with_store(&shared_store(&path)).is_err(),
                "{text}"
            );
            assert!(page.visible());
            assert_eq!(page.settings, RenderSettings::enhanced());
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
            fs::remove_file(&path).unwrap();
            page.close_with_store(&shared_store(&path)).unwrap();
            assert!(!page.visible());
            assert_eq!(load(root, &path).unwrap(), page.settings);
        }
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(save(&path, &RenderSettings::enhanced()).is_err());
        assert!(path.is_dir());
    }

    #[test]
    fn window_controls_round_trip_without_changing_render_preset() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-window");
        let path = scratch.0.join("config.json");
        let mut page = EnginePage::new(RenderSettings::original());
        page.open();
        page.selected = 11;
        page.cycle(1);
        assert_eq!(page.settings.window_size, Some((800, 600)));
        page.selected = 12;
        page.cycle(1);
        assert_eq!(page.settings.window_mode, WindowMode::Borderless);
        assert_eq!(page.settings.preset, Preset::Original);
        page.selected = 0;
        page.cycle(1);
        assert_eq!(page.settings.window_size, Some((800, 600)));
        assert_eq!(page.settings.window_mode, WindowMode::Borderless);
        page.close_with_store(&shared_store(&path)).unwrap();
        assert_eq!(load(&scratch.0, &path).unwrap(), page.settings);
        assert_eq!(EnginePage::LABELS.len(), page.values().len());
        assert!(EnginePage::row_bounds(12)[3] < 374.);
        assert!(EnginePage::row_bounds(EnginePage::LABELS.len() - 1)[3] < 374.);
    }

    #[test]
    fn smooth_animations_round_trips_in_config_json_under_both_presets() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-smooth-animations");
        let path = scratch.0.join("config.json");
        assert!(!load(&scratch.0, &path).unwrap().smooth_animations);

        // Original keeps it off and writes that out explicitly.
        save(&path, &RenderSettings::original()).unwrap();
        let reloaded = load(&scratch.0, &path).unwrap();
        assert!(!reloaded.smooth_animations);
        assert_eq!(reloaded.preset, Preset::Original);

        // Enhanced turns it on.
        save(&path, &RenderSettings::enhanced()).unwrap();
        let reloaded = load(&scratch.0, &path).unwrap();
        assert!(reloaded.smooth_animations);
        assert_eq!(reloaded, RenderSettings::enhanced());

        // A preset-only file written before the setting existed still resolves
        // to the preset's value.
        let mut config = Config::load(&path).unwrap();
        let mut fields = engine(&config).unwrap();
        fields.remove("smooth_animations");
        config
            .extensions
            .insert("engine".into(), Value::Object(fields));
        config.save(&path).unwrap();
        assert!(load(&scratch.0, &path).unwrap().smooth_animations);

        // Enhanced with it switched off keeps the choice.
        let mut custom = RenderSettings::enhanced();
        custom.smooth_animations = false;
        save(&path, &custom).unwrap();
        assert!(!load(&scratch.0, &path).unwrap().smooth_animations);
    }

    #[test]
    fn show_fps_overlay_defaults_off_and_round_trips_in_config_json() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("engine-fps-overlay");
        let path = scratch.0.join("config.json");
        assert!(!RenderSettings::original().show_fps_overlay);
        assert!(!RenderSettings::enhanced().show_fps_overlay);
        assert!(!load(&scratch.0, &path).unwrap().show_fps_overlay);

        let mut settings = RenderSettings::original();
        settings.show_fps_overlay = true;
        save(&path, &settings).unwrap();
        let reloaded = load(&scratch.0, &path).unwrap();
        assert!(reloaded.show_fps_overlay);
        assert_eq!(reloaded.preset, Preset::Original);

        let mut enhanced = RenderSettings::enhanced();
        enhanced.show_fps_overlay = true;
        save(&path, &enhanced).unwrap();
        let reloaded = load(&scratch.0, &path).unwrap();
        assert!(reloaded.show_fps_overlay);
        assert_eq!(reloaded.preset, Preset::Enhanced);

        // Turning it back off persists cleanly.
        enhanced.show_fps_overlay = false;
        save(&path, &enhanced).unwrap();
        assert!(!load(&scratch.0, &path).unwrap().show_fps_overlay);
    }
}

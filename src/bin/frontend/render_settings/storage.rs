//! Version-1 `engine` extension in the shared per-user config.
//! Startup is read-only. A changed F10 visit saves a complete snapshot while
//! preserving the legacy file, game paths and unknown JSON fields.
use super::{Preset, RenderSettings};
use openmt2001::player_config::Config;
use serde_json::{Map, Value};
use std::path::Path;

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
        let window = (settings.window_size, settings.window_mode);
        settings = RenderSettings::from_preset(preset);
        (settings.window_size, settings.window_mode) = window;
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
        page.close(&path).unwrap();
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
        page.close(&path).unwrap();
        assert!(!path.exists());
        page.open();
        page.selected = 2;
        page.cycle(-1);
        // Simulate path setup changing the file while F10 is open.
        let mut config = Config::parse(r#"{"version":1,"future":{"values":[1,true]},"engine":{"future_quality":{"enabled":true}}}"#).unwrap();
        config.game = Some(openmt2001::player_config::GamePaths::default());
        config.save(&path).unwrap();
        page.close(&path).unwrap();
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
        page.close(&path).unwrap();
        fs::write(root.join("engine.ini"), legacy).unwrap();
        assert_eq!(load(root, &path).unwrap(), RenderSettings::original());
        assert_eq!(fs::read_dir(root).unwrap().count(), 3);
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
            assert!(page.close(&path).is_err(), "{text}");
            assert!(page.visible());
            assert_eq!(page.settings, RenderSettings::enhanced());
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
            fs::remove_file(&path).unwrap();
            page.close(&path).unwrap();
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
        page.selected = 10;
        page.cycle(1);
        assert_eq!(page.settings.window_size, Some((800, 600)));
        page.selected = 11;
        page.cycle(1);
        assert_eq!(page.settings.window_mode, WindowMode::Borderless);
        assert_eq!(page.settings.preset, Preset::Original);
        page.selected = 0;
        page.cycle(1);
        assert_eq!(page.settings.window_size, Some((800, 600)));
        assert_eq!(page.settings.window_mode, WindowMode::Borderless);
        page.close(&path).unwrap();
        assert_eq!(load(&scratch.0, &path).unwrap(), page.settings);
        assert_eq!(EnginePage::LABELS.len(), page.values().len());
        assert!(EnginePage::row_bounds(11)[3] < 374.);
    }
}

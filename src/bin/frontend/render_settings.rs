//! Opt-in, engine-owned settings. Loading never writes the player's engine.ini.
//!
//! Values use lowercase names: `preset = original|enhanced|custom`,
//! `frame_layout = stretch|pillarbox` (Original and Enhanced default to stretch),
//! `render_scale = fixed|native|0.5..=2.0`, `msaa = 1|2|4|8`,
//! `post_aa = off|fxaa`, `anisotropy = 1|2|4|8|16`,
//! `present_filter = linear|nearest|sharp-bilinear`, `ui_filter = original|mmpx2x`,
//! `draw_distance_scale = 1.0..=2.0`, `texture_overrides = true|false`.
//! The last preset in a file selects its base; other keys override that base.
use std::{fmt, fs, path::Path};

macro_rules! named_values {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($variant),+ }
        impl $name {
            fn parse(value: &str) -> Option<Self> {
                match value { $($text => Some(Self::$variant),)+ _ => None }
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(match self { $(Self::$variant => $text),+ })
            }
        }
    };
}
named_values!(Preset { Original => "original", Enhanced => "enhanced", Custom => "custom" });
named_values!(FrameLayout { Stretch => "stretch", Pillarbox => "pillarbox" });
named_values!(PostAa { Off => "off", Fxaa => "fxaa" });
named_values!(PresentFilter { Linear => "linear", Nearest => "nearest", SharpBilinear => "sharp-bilinear" });
named_values!(UiFilter { Original => "original", Mmpx2x => "mmpx2x" });

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RenderScale {
    Fixed,
    Factor(f32),
    Native,
}
impl fmt::Display for RenderScale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixed => f.write_str("fixed"),
            Self::Native => f.write_str("native"),
            Self::Factor(value) => value.fmt(f),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderSettings {
    pub preset: Preset,
    pub render_scale: RenderScale,
    pub frame_layout: FrameLayout,
    /// Consumed by the MSAA follow-up to #653.
    #[allow(dead_code)]
    pub msaa: u8,
    /// Consumed by the FXAA follow-up to #653.
    #[allow(dead_code)]
    pub post_aa: PostAa,
    /// World textures with mipmaps; values above 1 also force trilinear filtering.
    pub anisotropy: u8,
    pub present_filter: PresentFilter,
    /// CPU-side UI atlas and cursor magnification, applied before upload.
    pub ui_filter: UiFilter,
    /// Far visibility and fog distances, on top of the in-game slider.
    pub draw_distance_scale: f32,
    /// Load player-local PNG replacements during GPU texture upload.
    pub texture_overrides: bool,
}
impl Default for RenderSettings {
    fn default() -> Self {
        Self::original()
    }
}
impl RenderSettings {
    pub fn original() -> Self {
        Self {
            preset: Preset::Original,
            render_scale: RenderScale::Fixed,
            frame_layout: FrameLayout::Stretch,
            msaa: 1,
            post_aa: PostAa::Off,
            anisotropy: 1,
            present_filter: PresentFilter::Linear,
            ui_filter: UiFilter::Original,
            draw_distance_scale: 1.,
            texture_overrides: false,
        }
    }
    pub fn enhanced() -> Self {
        Self {
            preset: Preset::Enhanced,
            render_scale: RenderScale::Native,
            msaa: 4,
            anisotropy: 16,
            present_filter: PresentFilter::SharpBilinear,
            ui_filter: UiFilter::Mmpx2x,
            ..Self::original()
        }
    }
    fn from_preset(preset: Preset) -> Self {
        match preset {
            Preset::Enhanced => Self::enhanced(),
            _ => Self {
                preset,
                ..Self::original()
            },
        }
    }
    pub fn load(profile_root: &Path) -> Self {
        let path = profile_root.join("engine.ini");
        match fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::original(),
            Err(error) => {
                eprintln!(
                    "Render settings: cannot read {}: {error}; using Original",
                    path.display()
                );
                Self::original()
            }
        }
    }
    pub fn parse(text: &str) -> Self {
        Self::parse_with_warning(text, |message| eprintln!("Render settings: {message}"))
    }
    fn parse_with_warning(text: &str, mut warn: impl FnMut(String)) -> Self {
        let mut entries = Vec::new();
        let mut preset = Preset::Original;
        for (index, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap().trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                warn(format!("line {}: expected key = value", index + 1));
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            if key == "preset" {
                preset = Preset::parse(value).unwrap_or_else(|| {
                    warn(format!("invalid preset {value:?}; using Original"));
                    Preset::Original
                });
            } else {
                entries.push((key, value));
            }
        }
        // A preset is a base, independent of its position in the file.
        let mut settings = Self::from_preset(preset);
        for (key, value) in entries {
            if let Err(error) = settings.set(key, value) {
                warn(error);
            }
        }
        settings
    }
    /// CLI precedence: file, then the selected preset, then overrides in order.
    pub fn apply_cli(&mut self, preset: Option<&str>, overrides: &[String]) {
        if let Some(value) = preset {
            *self = match value {
                "original" => Self::original(),
                "enhanced" => Self::enhanced(),
                _ => {
                    eprintln!("Render settings: invalid CLI preset {value:?}; using Original");
                    Self::original()
                }
            };
        }
        for entry in overrides {
            let result = match entry.split_once('=') {
                Some((key, value)) => self.set(key.trim(), value.trim()),
                None => Err(format!("invalid override {entry:?}; expected key=value")),
            };
            if let Err(error) = result {
                eprintln!("Render settings: {error}");
            }
        }
    }
    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let original = Self::original();
        // Bad values reset just this field, including when the base is Enhanced.
        macro_rules! assign {
            ($field:ident, $parsed:expr) => {
                match $parsed {
                    Some(parsed) => self.$field = parsed,
                    None => {
                        self.$field = original.$field;
                        return Err(format!("invalid {key}={value:?}; using Original value"));
                    }
                }
            };
        }
        match key {
            "frame_layout" => assign!(frame_layout, FrameLayout::parse(value)),
            "render_scale" => assign!(
                render_scale,
                match value {
                    "fixed" => Some(RenderScale::Fixed),
                    "native" => Some(RenderScale::Native),
                    _ => finite_range(value, 0.5, 2.).map(RenderScale::Factor),
                }
            ),
            "msaa" => assign!(
                msaa,
                value.parse().ok().filter(|v| matches!(v, 1 | 2 | 4 | 8))
            ),
            "post_aa" => assign!(post_aa, PostAa::parse(value)),
            "anisotropy" => assign!(
                anisotropy,
                value
                    .parse()
                    .ok()
                    .filter(|v| matches!(v, 1 | 2 | 4 | 8 | 16))
            ),
            "present_filter" => assign!(present_filter, PresentFilter::parse(value)),
            "ui_filter" => assign!(ui_filter, UiFilter::parse(value)),
            "draw_distance_scale" => assign!(draw_distance_scale, finite_range(value, 1., 2.)),
            "texture_overrides" => assign!(texture_overrides, value.parse::<bool>().ok()),
            _ => return Err(format!("unknown key {key:?}; ignored")),
        }
        self.preset = Preset::Custom;
        Ok(())
    }
    fn values(&self) -> [(&'static str, String); 9] {
        [
            ("frame_layout", self.frame_layout.to_string()),
            ("render_scale", self.render_scale.to_string()),
            ("msaa", self.msaa.to_string()),
            ("post_aa", self.post_aa.to_string()),
            ("anisotropy", self.anisotropy.to_string()),
            ("present_filter", self.present_filter.to_string()),
            ("ui_filter", self.ui_filter.to_string()),
            ("draw_distance_scale", self.draw_distance_scale.to_string()),
            ("texture_overrides", self.texture_overrides.to_string()),
        ]
    }
    pub fn startup_line(&self) -> String {
        let mut line = format!("Render settings: {}", self.preset);
        for ((key, value), (_, original)) in
            self.values().into_iter().zip(Self::original().values())
        {
            if value != original {
                line.push_str(&format!(" {key}={value}"));
            }
        }
        line
    }
}
fn finite_range(value: &str, min: f32, max: f32) -> Option<f32> {
    value
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && (min..=max).contains(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_layout_defaults_presets_and_cli() {
        assert_eq!(
            RenderSettings::original().frame_layout,
            FrameLayout::Stretch
        );
        assert_eq!(
            RenderSettings::enhanced().frame_layout,
            FrameLayout::Stretch
        );
        let mut settings = RenderSettings::parse("frame_layout=pillarbox");
        assert_eq!(settings.frame_layout, FrameLayout::Pillarbox);
        settings.apply_cli(Some("original"), &[]);
        assert_eq!(settings.frame_layout, FrameLayout::Stretch);
        settings.apply_cli(None, &["frame_layout=pillarbox".into()]);
        assert_eq!(settings.frame_layout, FrameLayout::Pillarbox);
        assert!(settings.startup_line().contains("frame_layout=pillarbox"));
    }
    #[test]
    fn original_is_default_and_empty_or_missing_file() {
        assert_eq!(RenderSettings::default(), RenderSettings::original());
        assert_eq!(
            RenderSettings::parse("  # empty\n"),
            RenderSettings::original()
        );
        let root = openmt2001::fixtures::scratch("render-settings-missing");
        // A unique, nonexistent child avoids modifying any existing settings.
        let root = root.join(format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        assert_eq!(RenderSettings::load(&root), RenderSettings::original());
        assert!(!root.exists());
        fs::create_dir(&root).unwrap();
        let path = root.join("engine.ini");
        fs::write(&path, "").unwrap();
        assert_eq!(RenderSettings::load(&root), RenderSettings::original());
        let text = "present_filter = nearest # retained verbatim\n";
        fs::write(&path, text).unwrap();
        assert_eq!(
            RenderSettings::load(&root).present_filter,
            PresentFilter::Nearest
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn every_key_round_trips() {
        for (key, values) in [
            ("frame_layout", vec!["stretch", "pillarbox"]),
            ("render_scale", vec!["fixed", "native", "0.5", "1", "2"]),
            ("msaa", vec!["1", "2", "4", "8"]),
            ("post_aa", vec!["off", "fxaa"]),
            ("anisotropy", vec!["1", "2", "4", "8", "16"]),
            (
                "present_filter",
                vec!["linear", "nearest", "sharp-bilinear"],
            ),
            ("ui_filter", vec!["original", "mmpx2x"]),
            ("draw_distance_scale", vec!["1", "1.5", "2"]),
            ("texture_overrides", vec!["true", "false"]),
        ] {
            for value in values {
                let settings = RenderSettings::parse(&format!("{key} = {value} # comment"));
                assert_eq!(
                    settings
                        .values()
                        .into_iter()
                        .find(|(k, _)| *k == key)
                        .unwrap()
                        .1,
                    value,
                    "{key}"
                );
                let encoded: String = settings
                    .values()
                    .into_iter()
                    .map(|(k, v)| format!("{k}={v}\n"))
                    .collect();
                assert_eq!(RenderSettings::parse(&encoded), settings, "{key}={value}");
            }
        }
        for preset in ["original", "enhanced", "custom"] {
            assert_eq!(
                RenderSettings::parse(&format!("preset={preset}"))
                    .preset
                    .to_string(),
                preset
            );
        }
    }
    #[test]
    fn invalid_values_reset_only_the_field_and_warn_once() {
        for (key, value) in [
            ("frame_layout", "bad"),
            ("render_scale", "NaN"),
            ("render_scale", "0.49"),
            ("render_scale", "2.01"),
            ("msaa", "3"),
            ("post_aa", "smaa"),
            ("anisotropy", "32"),
            ("present_filter", "cubic"),
            ("ui_filter", "nearest"),
            ("draw_distance_scale", "inf"),
            ("draw_distance_scale", "0.9"),
            ("draw_distance_scale", "2.1"),
            ("texture_overrides", "yes"),
        ] {
            let mut warnings = Vec::new();
            let settings = RenderSettings::parse_with_warning(
                &format!("preset=enhanced\n{key}={value}"),
                |w| warnings.push(w),
            );
            assert_eq!(warnings.len(), 1);
            let actual = settings
                .values()
                .into_iter()
                .find(|(k, _)| *k == key)
                .unwrap()
                .1;
            let original = RenderSettings::original()
                .values()
                .into_iter()
                .find(|(k, _)| *k == key)
                .unwrap()
                .1;
            assert_eq!(actual, original, "{key}");
        }
        for entry in ["unknown=true", "no equals", "preset=bad"] {
            let mut warnings = Vec::new();
            assert_eq!(
                RenderSettings::parse_with_warning(entry, |w| warnings.push(w)),
                RenderSettings::original()
            );
            assert_eq!(warnings.len(), 1);
        }
    }
    #[test]
    fn cli_preset_precedes_ordered_overrides() {
        let mut settings = RenderSettings::parse("present_filter=nearest\nmsaa=8");
        settings.apply_cli(
            Some("enhanced"),
            &[
                "msaa=2".into(),
                "present_filter=nearest".into(),
                "msaa=1".into(),
            ],
        );
        assert_eq!(settings.msaa, 1);
        assert_eq!(settings.present_filter, PresentFilter::Nearest);
        assert_eq!(settings.render_scale, RenderScale::Native);
        settings.apply_cli(Some("original"), &[]);
        assert_eq!(settings, RenderSettings::original());
        settings.apply_cli(None, &["present_filter=nearest".into()]);
        assert_eq!(settings.present_filter, PresentFilter::Nearest);
        settings.apply_cli(None, &["msaa=4".into(), "msaa=bad".into()]);
        assert_eq!(settings.msaa, RenderSettings::original().msaa);
        assert_eq!(settings.present_filter, PresentFilter::Nearest);
    }
    #[test]
    fn presets_and_startup_summary() {
        assert_eq!(
            RenderSettings::original().startup_line(),
            "Render settings: original"
        );
        let enhanced = RenderSettings::parse("preset=enhanced");
        assert_eq!(enhanced, RenderSettings::enhanced());
        assert_eq!(enhanced.post_aa, PostAa::Off);
        assert_eq!(enhanced.draw_distance_scale, 1.);
        assert!(!enhanced.texture_overrides);
        assert_eq!(
            enhanced.startup_line(),
            "Render settings: enhanced render_scale=native msaa=4 anisotropy=16 present_filter=sharp-bilinear ui_filter=mmpx2x"
        );
        assert_eq!(RenderSettings::parse("msaa=2\npreset=enhanced").msaa, 2);
    }
}

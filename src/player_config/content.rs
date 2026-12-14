//! The game files the engine reads while it starts a game and loads a city.
//! Setup checks a copy against this list before it offers "Start game", so a
//! folder with files deleted is explained in words instead of failing later.
//!
//! Every entry here is read with a hard failure by the engine's own loaders
//! (the connected-city start reads the road routes and the sun colours, the
//! city scene reads the era's road textures, the interface reads its fonts),
//! or is already required by `GamePaths::validate`. Files the engine skips when
//! they are absent are `optional`: they are reported, not refused.
use super::{GamePaths, discovery};
use crate::content_path::ContentPath as _;
use std::path::Path;

/// One file, named relative to the game folder. Files of the asset folder are
/// written as `Standard/...`, the name the disc uses; an installed game calls
/// that folder `gamedata`, and `exists` looks in both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Content {
    pub path: String,
    /// The engine starts without it (it skips the publisher movie).
    pub optional: bool,
}

const FONTS: [&str; 5] = [
    "tahoma10bldnoantip.tab",
    "tahoma11noantip.tab",
    "tahoma12bldnoantip.tab",
    "coppgoth23p.tab",
    "cust640p.tab",
];
const DEFAULT_SCRIPTS: [&str; 10] = [
    "ai",
    "auctioncamera",
    "blocksettings",
    "buildingsettings",
    "businesssettings",
    "commoditysettings",
    "default",
    "general",
    "hub",
    "sound",
];

/// Everything the engine reads at startup and city load, except the language
/// files, which depend on the chosen language (`language_content`).
pub fn engine_content() -> Vec<Content> {
    let mut files = vec![
        "mc.exe".to_owned(),
        "scripts/MAPS/intromap.lua".into(),
        "scripts/FLYBY1/hub.lua".into(),
        "scripts/GAMESTART/hub.lua".into(),
        "max/archive.DIR".into(),
        "max/archive.bin".into(),
        "max/BuildEditorModels/BuildFile.dat".into(),
        "Standard/Screens/DeepRed.tga".into(),
        "Standard/sound/high/spot_any_ui_lightclick.wav".into(),
        "Standard/route_smalltable.bin".into(),
        "Standard/SUNCOLS.tga".into(),
        "parameters/parameter.prm".into(),
        "parameters/timetable.prm".into(),
    ];
    files.extend(FONTS.map(|name| format!("Standard/fonts/{name}")));
    files.extend(DEFAULT_SCRIPTS.map(|name| format!("scripts/DEFAULT/{name}.lua")));
    files.extend((0..=crate::road_textures::LAST_ERA).flat_map(|era| {
        let year = crate::road_textures::decade(era);
        [format!("parameters/{year}.prm")].into_iter().chain(
            crate::road_textures::file_names(era)
                .map(|name| format!("Standard/roadtextures/{name}")),
        )
    }));
    let mut content: Vec<_> = files
        .into_iter()
        .map(|path| Content {
            path,
            optional: false,
        })
        .collect();
    content.push(Content {
        path: "Standard/infogrames.mpg".into(),
        optional: true,
    });
    content
}

/// Whether `relative` (see [`Content`]) is a file in the game folder `paths`.
pub fn exists(paths: &GamePaths, relative: &str) -> bool {
    let (area, name) = relative.split_once('/').unwrap_or(("", relative));
    let file = match area {
        "" => return paths.executable.is_file(),
        "Standard" => discovery::asset_file(&paths.assets, name),
        "max" => paths.scene_root.content_join(name),
        "scripts" => match scripts_root(paths) {
            Some(root) => root.content_join(name),
            None => return false,
        },
        _ => paths.assets.content_join(relative),
    };
    file.is_file()
}
fn scripts_root(paths: &GamePaths) -> Option<&Path> {
    paths.intro_map.parent().and_then(Path::parent)
}

/// A missing group, in the words a person uses for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    /// Names of the files that are absent, relative to the game folder.
    pub files: Vec<String>,
    /// Whether the engine cannot run without every one of them.
    pub fatal: bool,
}

/// What is absent from `paths`. Files a patch is able to supply (the language
/// banks) are left out when `patch_may_repair` is set, because the patch step
/// that follows can still add them.
pub fn missing(paths: &GamePaths, patch_may_repair: bool) -> Vec<Missing> {
    let mut fatal = Vec::new();
    let mut optional = Vec::new();
    for item in engine_content() {
        if !exists(paths, &item.path) {
            let list = if item.optional {
                &mut optional
            } else {
                &mut fatal
            };
            list.push(item.path);
        }
    }
    for (name, repairable) in language_content(&paths.language) {
        let found = if name.ends_with(".tga") {
            discovery::loading_image(&paths.assets, &paths.language, name).is_file()
        } else {
            paths.language.content_join(name).is_file()
        };
        if !found && !(repairable && patch_may_repair) {
            let locale = paths
                .language
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            fatal.push(format!("language/{locale}/{name}"));
        }
    }
    let mut groups = Vec::new();
    if !fatal.is_empty() {
        groups.push(Missing {
            files: fatal,
            fatal: true,
        });
    }
    if !optional.is_empty() {
        groups.push(Missing {
            files: optional,
            fatal: false,
        });
    }
    groups
}

/// Whether the files that are absent are all in the scene archive folder
/// (`max`). The original installer's Minimum setup type leaves that folder on
/// the disc, so an installed game that lacks only these files is a Minimum
/// install and needs the disc as well.
pub fn only_scene_files(files: &[String]) -> bool {
    !files.is_empty()
        && files.iter().all(|file| {
            file.split(['/', '\\'])
                .next()
                .is_some_and(|area| area.eq_ignore_ascii_case("max"))
        })
}

/// The files the engine cannot run without that are absent from `paths`
/// (a patch may still add the language banks).
pub fn fatal_gaps(paths: &GamePaths) -> Vec<String> {
    missing(paths, true)
        .into_iter()
        .filter(|group| group.fatal)
        .flat_map(|group| group.files)
        .collect()
}

/// The files of the language in the folder `language` and whether a patch can
/// supply them: the patch ships the text banks of every language, not the
/// loading pictures. Only the language that shows the legal notice needs its
/// picture.
pub fn language_content(language: &Path) -> Vec<(&'static str, bool)> {
    let mut files = vec![("tycoon.off", true), ("tycoon.bin", true)];
    if discovery::shows_warning(language) {
        files.push(("Warning.tga", false));
    }
    files.push(("loading.tga", false));
    files
}

/// The report line for optional files that are absent.
pub fn optional_note(files: &[String]) -> String {
    let names: Vec<&str> = files
        .iter()
        .map(|file| match file.as_str() {
            "Standard/infogrames.mpg" => "the publisher movie",
            _ => "an optional game file",
        })
        .collect();
    format!(
        "Missing: {}. The game starts without {}.",
        names.join(" and "),
        if names.len() == 1 { "it" } else { "them" }
    )
}

/// A folder name a person recognizes for a missing file.
pub fn area_label(relative: &str) -> &'static str {
    match relative.split(['/', '\\']).next().unwrap_or("") {
        "mc.exe" => "the game program (mc.exe)",
        "max" => "the max folder",
        "scripts" => "the scripts folder",
        "parameters" => "the parameters folder",
        "language" => "the language folder",
        _ => "the gamedata folder",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A tree holding every file of the list (the files hold invented bytes).
    pub(crate) fn complete(root: &Path) -> GamePaths {
        discovery::tests::tree(root)
    }

    #[test]
    fn the_list_names_the_road_textures_of_every_era_and_the_year_banks() {
        let paths: Vec<_> = engine_content().into_iter().map(|c| c.path).collect();
        for year in (1930..=2000).step_by(10) {
            assert!(paths.contains(&format!("parameters/{year}.prm")), "{year}");
            for variant in ["A", "B"] {
                assert!(
                    paths.contains(&format!("Standard/roadtextures/road_{year}_{variant}.tga")),
                    "{year} {variant}"
                );
            }
        }
        let unique: std::collections::BTreeSet<_> = paths.iter().collect();
        assert_eq!(unique.len(), paths.len(), "no file is listed twice");
    }

    #[test]
    fn a_complete_copy_misses_nothing_and_each_deleted_file_is_named() {
        let temp = tempfile::tempdir().unwrap();
        let paths = complete(temp.path());
        assert!(missing(&paths, false).is_empty());
        for item in engine_content() {
            let relative = item.path.replacen("Standard", "gamedata", 1);
            let file = temp.path().join(&relative);
            let kept = fs::read(&file).unwrap();
            fs::remove_file(&file).unwrap();
            let groups = missing(&paths, false);
            assert_eq!(groups.len(), 1, "{}", item.path);
            assert_eq!(groups[0].files, std::slice::from_ref(&item.path));
            assert_eq!(groups[0].fatal, !item.optional, "{}", item.path);
            fs::write(&file, kept).unwrap();
        }
    }

    #[test]
    fn differently_cased_names_and_the_cabinet_folder_name_count_as_present() {
        let temp = tempfile::tempdir().unwrap();
        let paths = complete(temp.path());
        fs::rename(
            temp.path().join("gamedata/route_smalltable.bin"),
            temp.path().join("gamedata/ROUTE_SmallTable.BIN"),
        )
        .unwrap();
        assert!(missing(&paths, false).is_empty());
        fs::rename(temp.path().join("gamedata"), temp.path().join("Standard")).unwrap();
        let moved = GamePaths {
            assets: temp.path().into(),
            ..paths
        };
        assert!(missing(&moved, false).is_empty());
    }

    #[test]
    fn only_a_game_lacking_just_the_scene_archive_has_only_scene_gaps() {
        let temp = tempfile::tempdir().unwrap();
        let paths = complete(temp.path());
        assert!(!only_scene_files(&fatal_gaps(&paths)));
        // One file of the scene folder, and then no scene folder at all.
        fs::remove_file(paths.scene_root.join("archive.bin")).unwrap();
        assert!(only_scene_files(&fatal_gaps(&paths)));
        fs::remove_dir_all(&paths.scene_root).unwrap();
        assert!(only_scene_files(&fatal_gaps(&paths)));
        // Something else gone as well: not explained as a Minimum install.
        fs::remove_file(temp.path().join("parameters/parameter.prm")).unwrap();
        assert!(!only_scene_files(&fatal_gaps(&paths)));
        assert!(only_scene_files(&["max/a".into(), "MAX\\b".into()]));
        assert!(!only_scene_files(&[]));
        assert!(!only_scene_files(&["scripts/max/a".into()]));
    }

    #[test]
    fn a_patch_may_supply_the_language_banks_but_nothing_else() {
        let temp = tempfile::tempdir().unwrap();
        let paths = complete(temp.path());
        fs::remove_file(paths.language.join("tycoon.bin")).unwrap();
        assert_eq!(missing(&paths, false)[0].files, ["language/usa/tycoon.bin"]);
        assert!(missing(&paths, true).is_empty());
        fs::remove_file(paths.language.join("loading.tga")).unwrap();
        assert_eq!(missing(&paths, true)[0].files, ["language/usa/loading.tga"]);
    }
}

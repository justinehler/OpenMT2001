//! Bounded discovery within one selected folder; original files are read-only.
use super::GamePaths;
use crate::content_path::ContentPath as _;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub(super) const VERSION_GUIDANCE: &str =
    "Recognized original versions: 1.0, 1.2, 1.3, 1.4. Rules target version 1.4 for every copy.";
const MAX_STARTUP_RESOURCE_BYTES: u64 = 64 * 1024 * 1024;

const MAP_HASH: &str = "e03f38bb8992f0a82587a76bdcdae8eeb9d94b80847c3de89e51dc22c01787f2";
// Metadata from the supplied 1.4 patch. No original bytes are distributed.
const LANGUAGES: &[(&str, &str, &str)] = &[
    (
        "dan",
        "db0a85b95440af209a596fe39763c2f97419d7f143cddd10f1d2c854ce5ac290",
        "2bb49856e4d93df3a8ea6c0eb6ff02ae4a9194f9080fc895bef38d2224bcc671",
    ),
    (
        "f",
        "3bb70bbf0d8de471361d586b3ab2764cd62000fa56229df173a62196a5356512",
        "8e7176658f4fd7915a1ca13f405f955323a41e18723b597bb8bf8ad04d16d2f7",
    ),
    (
        "fin",
        "e272590af097fb96ca8e6c2b318d4404814cd0e0eeb1aba318e166b1cc008a37",
        "64f7984684f9ac2a1ed8a51db8e9d8e012baf36c54b97736d7dc7cc97265ce77",
    ),
    (
        "gb",
        "6f7d1c6e60c9525a6fca00c19e57ebbfc6453a85ee13bd1d76e603dc5833908c",
        "2ec96c0df418279d8e3ec92d2bdca95ae2bf4744653ec62713f40a648ff53dd0",
    ),
    (
        "ger",
        "1743cdc41ef3efd908bb764b1c108e7db2596f420e8a5a547f9227fa9f36cf29",
        "a9908c1cab064ec25641ac607734412f88dfbbe026ba5b27aaaeb77602a22301",
    ),
    (
        "hol",
        "b698ef58b950a589457954a96d9749e913da05e1dc08bc987219b35df7cd42ed",
        "511134ce0418d146c3d6995f7268f2e87dabb80ffdf0421701cc65b092a7599b",
    ),
    (
        "ita",
        "be38de8fa9df85c4d351d021963e2bc4496d33e77d675481c4ee316aa1800bf1",
        "57c92425996dbca2d1ea19ec097d573102d38310f128830263ba98b2c6dd60e6",
    ),
    (
        "nor",
        "e1205306878f64c52f2ab091c378f1eecd7e6c3b3adbd401c0c5df586d710299",
        "d42093a54b68b03a7e5145744409bb73e47da08f45fb6e4abee5ed9febd6977b",
    ),
    (
        "spa",
        "7c5eb1c79df7b52d4c24ac4b63f0b7d26e88ab33560ca9df71d6a2cf830b41d5",
        "763a46f4bba9dbf14e18b5db810ebd974c1b35ec71df96eda2f4bc91078c8feb",
    ),
    (
        "swe",
        "3a19e352cc0d5007391434c9dbaca81648e6e28b6eb5b8c6d779d457b8a34767",
        "cc63e9f59950e00bf6e034c33da691d289ed359cccece3321edb277de669c63d",
    ),
    (
        "usa",
        "54a2c8adf44e37138bcaf36bf9c9218e0543880e308a0b9cc9a883ee98265b4d",
        "4d5e302035f3579d2c0cb8cd35a58abae5ea6d8159e6c3661bef091fedff6c38",
    ),
];

pub fn languages() -> impl Iterator<Item = &'static str> {
    LANGUAGES.iter().map(|row| row.0)
}

/// The original shows its legal notice only when it runs in the language
/// `usa`, and reads the picture from that language's folder. Every other
/// language goes from the studio logo straight to its loading picture, and
/// copies in those languages ship no notice picture.
pub fn shows_warning(language: &Path) -> bool {
    language
        .file_name()
        .is_some_and(|code| code.eq_ignore_ascii_case("usa"))
}

fn require(path: &Path, directory: bool) -> Result<(), String> {
    if if directory {
        path.is_dir()
    } else {
        path.is_file()
    } {
        Ok(())
    } else {
        Err(format!(
            "Missing {}: '{}'. Select the complete extracted or installed game folder.",
            if directory { "folder" } else { "file" },
            path.display()
        ))
    }
}
pub(super) fn digest(path: &Path) -> Result<String, String> {
    let read = || -> std::io::Result<String> {
        let mut file = fs::File::open(path)?;
        if file.metadata()?.len() > MAX_STARTUP_RESOURCE_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "file is too large for a game startup resource",
            ));
        }
        let mut digest = Sha256::new();
        let mut bytes = [0; 65536];
        loop {
            let n = file.read(&mut bytes)?;
            if n == 0 {
                break;
            }
            digest.update(&bytes[..n]);
        }
        Ok(format!("{:x}", digest.finalize()))
    };
    read().map_err(|e| format!("OpenMT2001 could not read '{}': {e}. Re-copy this file from your complete original game, or select another source in setup.", path.display()))
}

/// Only metadata is retained in config to suppress repeated version notices.
pub struct VersionNotice {
    pub fingerprint: String,
    pub message: String,
    /// The changed-content sentence alone, for the setup report, which already
    /// names the version.
    pub content_differences: Option<String>,
    /// Whether setup should present this copy with a warning: an unrecognised
    /// executable or files that are really missing. An older supported
    /// version is an ordinary copy.
    pub warning: bool,
}

/// Version identification is advisory. Unknown/older files are never rewritten
/// or rejected here; consumers still report unsupported data as they encounter it.
pub fn version_notice(paths: &GamePaths) -> Result<Option<VersionNotice>, String> {
    let exe = digest(&paths.executable)?;
    let mut fingerprint = Sha256::new();
    fingerprint.update(&exe);
    let version = executable_version(&exe);
    let scripts = paths
        .intro_map
        .parent()
        .and_then(Path::parent)
        .ok_or("Missing script root")?;
    let mut changed_scripts = 0;
    let mut missing_scripts = 0;
    for (name, expected) in PATCHED_SCRIPTS {
        let path = scripts.content_join(name);
        let actual = match fs::metadata(&path) {
            Ok(_) => digest(&path)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                missing_scripts += 1;
                "missing".into()
            }
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        fingerprint.update(&actual);
        if actual != *expected {
            changed_scripts += 1;
        }
    }
    let mut changed_resources = 0;
    for (path, expected) in [
        (paths.intro_map.clone(), Some(MAP_HASH)),
        (
            paths.language.content_join("tycoon.off"),
            language_hash(&paths.language, true),
        ),
        (
            paths.language.content_join("tycoon.bin"),
            language_hash(&paths.language, false),
        ),
    ] {
        let actual = digest(&path)?;
        fingerprint.update(&actual);
        if Some(actual.as_str()) != expected {
            changed_resources += 1;
        }
    }
    // Kept short: setup shows this inside a dialog that cannot scroll.
    let differences_found = changed_scripts + changed_resources > 0;
    let sentence = differences_found.then(|| {
        format!(
            "Unlike 1.4 or missing: {changed_scripts} script files, {changed_resources} map/language files. Some fixes, text or map changes may be absent."
        )
    });
    let content_differences = sentence
        .clone()
        .filter(|_| !is_ordinary_difference(version, missing_scripts));
    let differences: Vec<_> = (version != "1.4")
        .then(|| format!("Executable version: {version}."))
        .into_iter()
        .chain(sentence)
        .collect();
    if differences.is_empty() {
        return Ok(None);
    }
    Ok(Some(VersionNotice {
        fingerprint: format!("{:x}", fingerprint.finalize()),
        message: format!(
            "{}\n\nOpenMT2001 will try these files as supplied. Some features may be unavailable. {VERSION_GUIDANCE} Run --setup to select another source or supply your own patch file.\n\nContinue with this copy?",
            differences.join("\n\n")
        ),
        warning: version == "unrecognized" || content_differences.is_some(),
        content_differences,
    }))
}
/// A recognised release (1.0, 1.2, 1.3, 1.4) whose script, map and language
/// files simply differ from 1.4 is an ordinary copy: setup says nothing alarming
/// about it. An unrecognised executable, or a file that is really missing, still
/// gets the warning.
pub(super) fn is_ordinary_difference(version: &str, missing_files: usize) -> bool {
    version != "unrecognized" && missing_files == 0
}
/// Whole-file identities label provenance only; they never select game rules.
pub(super) fn executable_version(hash: &str) -> &'static str {
    crate::executable::release::Release::from_digest(hash).label()
}
fn language_hash(path: &Path, offsets: bool) -> Option<&'static str> {
    let code = path.file_name()?.to_str()?;
    LANGUAGES
        .iter()
        .find(|row| row.0.eq_ignore_ascii_case(code))
        .map(|row| if offsets { row.1 } else { row.2 })
}

pub(super) fn validate(paths: &GamePaths) -> Result<(), String> {
    for path in [
        asset_directory(&paths.assets),
        paths.assets.content_join("parameters"),
        paths
            .intro_map
            .parent()
            .and_then(Path::parent)
            .ok_or("Intro map must be in scripts/MAPS")?
            .content_join("DEFAULT"),
    ] {
        require(&path, true)?;
    }
    for path in [
        paths.scene_root.content_join("archive.DIR"),
        paths.scene_root.content_join("archive.bin"),
        paths
            .scene_root
            .content_join("BuildEditorModels/BuildFile.dat"),
        asset_file(&paths.assets, "Screens/DeepRed.tga"),
        asset_file(&paths.assets, "sound/high/spot_any_ui_lightclick.wav"),
        loading_image(&paths.assets, &paths.language, "loading.tga"),
    ] {
        require(&path, false)?;
    }
    if shows_warning(&paths.language) {
        require(
            &loading_image(&paths.assets, &paths.language, "Warning.tga"),
            false,
        )?;
    }
    for path in [
        &paths.executable,
        &paths.intro_map,
        &paths.language.content_join("tycoon.off"),
        &paths.language.content_join("tycoon.bin"),
    ] {
        require(path, false)?;
    }
    Ok(())
}

/// Installed copies keep these images in language/<locale>; extracted installer
/// assets keep them in the folder of their disc group (`US/language/usa`,
/// `English/language/gb`, ...) while patched banks live in a separate payload.
pub fn loading_image(assets: &Path, language: &Path, name: &str) -> PathBuf {
    let code = language.file_name().unwrap_or_default();
    std::iter::once(language.content_join(name))
        .chain(
            super::language::language_parents(assets)
                .into_iter()
                .map(|parent| parent.content_join(code).content_join(name)),
        )
        .chain([assets.content_join("US/language/usa").content_join(name)])
        .find(|p| p.is_file())
        .unwrap_or_else(|| language.content_join(name))
}

/// Whether a folder holds the game as setup itself unpacks a disc, or as
/// `unshield` and other extractors leave it: the asset folder under either
/// of its names, the parameters and the scripts. Installer or patch pieces
/// lack the last two.
fn unpacked(folder: &Path) -> bool {
    ["gamedata", "Standard"]
        .iter()
        .any(|name| folder.content_join(name).is_dir())
        && folder.content_join("parameters").is_dir()
        && folder.content_join("scripts").is_dir()
}

/// Accepts an installed game root (or its single Monopoly Tycoon child), or a
/// folder that holds the game already unpacked (`Standard`, `parameters`,
/// `scripts`, the language folders of the disc's groups). Disc/cabinet/ISO
/// sources are detected but never mounted or extracted here.
/// Selection never descends through unrelated folders or follows a broad search.
pub fn discover(folder: &Path, locale: Option<&str>) -> Result<GamePaths, String> {
    if super::disc::is_disc_image_name(folder) {
        let kind = if folder
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("iso"))
        {
            "an ISO disc image"
        } else {
            "a disc image"
        };
        return Err(format!(
            "This is {kind}. Use game source setup to read it without running an installer."
        ));
    }
    require(folder, true)?;
    let folder = crate::path_resolve::canonicalize(folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?;
    let installed = [folder.clone(), folder.content_join("Monopoly Tycoon")]
        .into_iter()
        .find(|p| p.content_join("gamedata").is_dir() || unpacked(p));
    if let Some(root) = installed {
        if root.content_join(".incomplete").exists() {
            return Err(format!(
                "'{}' is a copy that did not finish. Run setup again to make a new one.",
                folder.display()
            ));
        }
        let languages = super::language::folders(&root, locale);
        let language = languages
            .iter()
            .find(|p| super::language::is_complete(p))
            .or_else(|| languages.first())
            .cloned()
            .unwrap_or_else(|| {
                root.content_join("language")
                    .content_join(locale.unwrap_or("usa"))
            });
        return Ok(GamePaths {
            assets: root.clone(),
            scene_root: root.content_join("max"),
            executable: root.content_join("mc.exe"),
            intro_map: root.content_join("scripts/MAPS/intromap.lua"),
            language,
        });
    }
    if [folder.clone(), folder.content_join("Monopoly Tycoon")]
        .iter()
        .any(|p| p.content_join("data1.cab").is_file())
    {
        return Err(format!(
            "'{}' is a disc/installer folder, not an installed game. Use game source setup to read its InstallShield cabinets into a private folder without running an installer.",
            folder.display()
        ));
    }
    if folder.content_join("Standard").is_dir()
        || folder.content_join("Essential").is_dir()
        || folder.content_join("payload/Essential").is_dir()
    {
        return Err(format!(
            "OpenMT2001 found installer or patch pieces in '{}', rather than a complete installed game. A patch alone does not include the full game. Choose a complete installed game folder or your full original disc or ISO; no installer will run.",
            folder.display()
        ));
    }
    Err(format!(
        "No installed Monopoly Tycoon game found at '{}'. Select the folder containing mc.exe, gamedata, max, scripts and language or choose the original disc/ISO in setup. No installer will run.",
        folder.display()
    ))
}

#[cfg(test)]
#[path = "discovery_tests.rs"]
pub(super) mod tests;

/// The disc cabinets call the asset folder `Standard`; an installed game calls it
/// `gamedata`, which is where the original executable opens these files. The 1.4
/// patch writes into that installed folder and ships only the files it adds, so a
/// copy holding both names is one folder: each file comes from `gamedata` if it
/// is there and from `Standard` otherwise.
pub(super) fn asset_file(assets: &Path, name: &str) -> PathBuf {
    let installed = assets.content_join("gamedata").content_join(name);
    if installed.is_file() {
        installed
    } else {
        asset_directory(assets).content_join(name)
    }
}

/// The folder expected to hold the complete set, so errors name the right one.
fn asset_directory(assets: &Path) -> PathBuf {
    let standard = assets.content_join("Standard");
    let installed = assets.content_join("gamedata");
    if !standard.is_dir() && installed.is_dir() {
        installed
    } else {
        standard
    }
}

const PATCHED_SCRIPTS: &[(&str, &str)] = &[
    (
        "COMPLETE_SEQUENCE/hub.lua",
        "8fbea7e77e48478e475dff2f6534d50663a5bdd8b87f17c5a9ea3b4bbaa6754f",
    ),
    (
        "DEFAULT/general.lua",
        "0f167c10b5dd7bebe27bb5300d4c95af0bb720c7d542286b124d807d9b216988",
    ),
    (
        "DEFAULT/hub.lua",
        "ccedbede3a4f36e392e6b9ca5f6b9689450048f77ae19e6b5b173c624caaf24d",
    ),
    (
        "GAMESTART/hub.lua",
        "e97a4016ff65d615bafcf1d1cff647beaaf67abbb3f1b51e1ee5e7a6f150ac93",
    ),
    (
        "LOSE_SEQUENCE/hub.lua",
        "ebe53f907b55797be38916a3edadf07e17c7e062e55c2ede7415279ead0f24ef",
    ),
    (
        "NET1/hub.lua",
        "9836c3e3a85d18309a98d50bc6fe44bdd8b457824f936f1b9e5ff3e9d38327cf",
    ),
    (
        "NET2/hub.lua",
        "b46d8ceb74d407163dad283ab30893b7bc5ed16fa83b1004b9da940626444709",
    ),
    (
        "NET3/hub.lua",
        "d6d61f6c37fea819ae789982c2bc23a8d241fb34207745c4c4cca36adcb17ddb",
    ),
    (
        "NET4/hub.lua",
        "c1e84b36c88037e71652c7cef30d1b16698f30fe7170c638407335bc1e63fca7",
    ),
    (
        "NET5/hub.lua",
        "84270636bc306d0508e4a0ffb4ff58294884582d5ff519ae175bf21846032309",
    ),
    (
        "NET6/hub.lua",
        "5ebd014ae27835c3fa47008b236eba20abf27e153236848eda589f70d00038ac",
    ),
    (
        "SCENARIO1/initialpref.lua",
        "38c9101b2c9930b9bf2b2b83d77ab8d6db2b76b0b244d6d5e79f1320fb0f40b0",
    ),
    (
        "SCENARIO14/initialpref.lua",
        "2495b9ea7acb86efbedfcb3ff8fa0d2824735d4c5e5f9c67da460dafe93d321d",
    ),
    (
        "WIN_SEQUENCE/hub.lua",
        "eec559c5f86a394f4f1422a6722a0060974e2093b498d313eb05bbd6f753d043",
    ),
    (
        "net0/hub.lua",
        "b3a0d44e69bef1ebdb56044538820aef5e299b9b635002f0b159da5846954759",
    ),
];

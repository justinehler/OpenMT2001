//! Read-only startup preflight using the same bounded format readers as play.
use super::{GamePaths, discovery};
use crate::content_path::ContentPath as _;
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

fn damaged(path: &Path, reason: impl std::fmt::Display) -> String {
    format!(
        "OpenMT2001 cannot use '{}': {reason}. Re-copy this file from your original game, or choose another game folder or disc in setup.",
        path.display()
    )
}
fn read(path: &Path) -> Result<Vec<u8>, String> {
    // Metadata/loose startup resources are small; a corrupt size must not
    // request an arbitrary allocation. The large scene payload is quick-opened.
    let file = fs::File::open(path).map_err(|e| damaged(path, e))?;
    let mut bytes = Vec::new();
    file.take(64 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| damaged(path, e))?;
    if bytes.len() > 64 * 1024 * 1024 {
        return Err(damaged(
            path,
            "startup resource exceeds the supported size limit",
        ));
    }
    Ok(bytes)
}
fn quick_open(path: &Path) -> Result<u64, String> {
    let mut file = fs::File::open(path).map_err(|e| damaged(path, e))?;
    let size = file.metadata().map_err(|e| damaged(path, e))?.len();
    let mut byte = [0];
    if file.read(&mut byte).map_err(|e| damaged(path, e))? == 0 {
        return Err(damaged(path, "the file is empty"));
    }
    Ok(size)
}
pub(super) fn validate(paths: &GamePaths) -> Result<(), String> {
    let executable = read(&paths.executable)?;
    crate::pe::PeImage::parse(&executable).map_err(|e| damaged(&paths.executable, e))?;
    let off = paths.language.content_join("tycoon.off");
    let bin = paths.language.content_join("tycoon.bin");
    crate::packed_language::PackedLanguage::parse(&read(&off)?, read(&bin)?)
        .map_err(|e| damaged(&off, format!("language pair with '{}': {e}", bin.display())))?;
    let directory = paths.scene_root.content_join("archive.DIR");
    let archive = paths.scene_root.content_join("archive.bin");
    let index = crate::archive::ArchiveIndex::parse(&read(&directory)?, quick_open(&archive)?)
        .map_err(|e| {
            damaged(
                &directory,
                format!("archive pair with '{}': {e}", archive.display()),
            )
        })?;
    validate_profile_archive(&index, &archive)?;
    let build = paths
        .scene_root
        .content_join("BuildEditorModels/BuildFile.dat");
    crate::build_file::BuildFile::parse(&read(&build)?).map_err(|e| damaged(&build, e))?;
    let scripts = paths
        .intro_map
        .parent()
        .and_then(Path::parent)
        .ok_or("Intro map must be in scripts/MAPS")?;
    for path in std::iter::once(paths.intro_map.clone())
        .chain(["DEFAULT/general.lua", "DEFAULT/hub.lua"].map(|name| scripts.content_join(name)))
    {
        quick_open(&path)?;
    }
    for name in [
        "fonts/tahoma12bldnoantip.tab",
        "fonts/tahoma10bldnoantip.tab",
    ] {
        let path = discovery::asset_file(&paths.assets, name);
        crate::font::Font::parse(&read(&path)?).map_err(|e| damaged(&path, e))?;
    }
    let sound = discovery::asset_file(&paths.assets, "sound/high/spot_any_ui_lightclick.wav");
    crate::pcm_audio::mono16(&read(&sound)?).map_err(|e| damaged(&sound, e))?;
    #[cfg(feature = "native")]
    for path in [
        Some(discovery::asset_file(&paths.assets, "Screens/DeepRed.tga")),
        discovery::shows_warning(&paths.language)
            .then(|| discovery::loading_image(&paths.assets, &paths.language, "Warning.tga")),
        Some(discovery::loading_image(
            &paths.assets,
            &paths.language,
            "loading.tga",
        )),
    ]
    .into_iter()
    .flatten()
    {
        image::open(&path).map_err(|e| damaged(&path, e))?;
    }
    Ok(())
}

/// Shared with the profile screen, so setup and play accept the same collection.
pub fn validate_profile_textures(bytes: &[u8]) -> Result<crate::texture::TextureSet<'_>, String> {
    let textures = crate::texture::TextureSet::parse(bytes).map_err(|e| e.to_string())?;
    if textures.textures.get(287).is_none() {
        return Err("OpenMT2001 cannot use profile asset 'GenericTextures640/textures.gtd': required UI controls are missing. Re-copy the archive from your original game, or pick another source in setup.".into());
    }
    Ok(textures)
}
fn validate_profile_archive(
    index: &crate::archive::ArchiveIndex,
    archive: &Path,
) -> Result<(), String> {
    let mut file = fs::File::open(archive).map_err(|e| damaged(archive, e))?;
    let mut payload = |name: &str| -> Result<Vec<u8>, String> {
        let mut read_entry = || -> Result<Vec<u8>, String> {
            let entry = index
                .find(name)
                .ok_or("required profile resource is missing")?;
            if entry.length > 64 * 1024 * 1024 {
                return Err("profile resource exceeds the supported size limit".into());
            }
            file.seek(SeekFrom::Start(entry.offset))
                .map_err(|e| e.to_string())?;
            let mut bytes = Vec::new();
            (&mut file)
                .take(entry.length)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() as u64 != entry.length {
                return Err("profile resource is truncated".into());
            }
            Ok(bytes)
        };
        read_entry().map_err(|e| damaged(archive, format!("'{name}': {e}")))
    };
    let generic = "gamedata2/GenericTextures640/textures.gtd";
    validate_profile_textures(&payload(generic)?)
        .map_err(|e| damaged(archive, format!("'{generic}': {e}")))?;
    let fonts = "gamedata2/font640/textures.gtd";
    let font_bytes = payload(fonts)?;
    let fonts = crate::texture::TextureSet::parse(&font_bytes).map_err(|e| damaged(archive, e))?;
    if fonts.textures.get(6..8).is_none() {
        return Err(damaged(
            archive,
            "'font640/textures.gtd' has incomplete profile fonts",
        ));
    }
    let login_name = "gamedata2/brand_new_panels/login_select.tm";
    let login_bytes = payload(login_name)?;
    let login = crate::mesh::CachedMesh::parse(&login_bytes)
        .map_err(|e| damaged(archive, format!("'{login_name}': {e}")))?;
    if crate::ui_mesh::regions(&login, 0)
        .map_err(|e| damaged(archive, e))?
        .get(9)
        .is_none()
    {
        return Err(damaged(
            archive,
            "'login_select.tm' has incomplete profile controls",
        ));
    }
    let confirm_name = "gamedata2/brand_new_panels/confirm_panel.tm";
    let confirm_bytes = payload(confirm_name)?;
    let confirm = crate::mesh::CachedMesh::parse(&confirm_bytes)
        .map_err(|e| damaged(archive, format!("'{confirm_name}': {e}")))?;
    if crate::ui_mesh::regions(&confirm, 0)
        .map_err(|e| damaged(archive, e))?
        .get(3)
        .is_none()
    {
        return Err(damaged(
            archive,
            "'confirm_panel.tm' has incomplete profile controls",
        ));
    }
    let mut checked = std::collections::BTreeSet::new();
    for mesh in [&login, &confirm] {
        for part in &mesh.parts {
            let name = mesh
                .texture_names
                .get(part.texture as usize)
                .ok_or_else(|| {
                    damaged(archive, "profile mesh references a missing texture name")
                })?;
            let key = name.replace('\\', "/").to_ascii_lowercase();
            if checked.insert(key) {
                let bytes = payload(name)?;
                let textures = crate::texture::TextureSet::parse(&bytes)
                    .map_err(|e| damaged(archive, format!("'{name}': {e}")))?;
                if textures.textures.is_empty() {
                    return Err(damaged(
                        archive,
                        format!("'{name}' is an empty texture collection"),
                    ));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "validation/tests.rs"]
pub(crate) mod tests;

//! Player-local texture export. Sources supply the exact RGBA bytes used at upload,
//! including complete atlas pages rather than their individual source rectangles.

use crate::{archive::ArchiveIndex, pe::PeImage, scene_assets, texture::TextureSet};
use image::{GrayImage, RgbaImage, imageops::FilterType};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

pub const NOTICE: &str = "Output derives from the player's own copy, for local use only. Never redistribute these textures.";

/// A decoded upload, before optional renderer filters or texture overrides.
pub struct Texture<'a> {
    pub name: &'a str,
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [u8],
}

/// Streaming keeps large archives from requiring another complete decoded copy.
/// Tests can supply textures without opening any original files.
pub trait TextureSource {
    fn enumerate(
        &self,
        visit: &mut dyn FnMut(Texture<'_>) -> Result<(), String>,
    ) -> Result<(), String>;
}

/// Original archive resources plus the installed era-road images. Parsing,
/// saturation, cache-hit handling, padding and packing stay in engine loaders.
pub struct OriginalTextures<'a> {
    pub executable: &'a [u8],
    pub directory: &'a [u8],
    pub archive: &'a [u8],
    pub assets: &'a Path,
}

impl TextureSource for OriginalTextures<'_> {
    fn enumerate(
        &self,
        visit: &mut dyn FnMut(Texture<'_>) -> Result<(), String>,
    ) -> Result<(), String> {
        let image = PeImage::parse(self.executable)?;
        let index = ArchiveIndex::parse(self.directory, self.archive.len() as u64)
            .map_err(|e| e.to_string())?;
        for entry in &index.entries {
            let path = entry.path.to_ascii_lowercase();
            if !path.ends_with(".gtd") && !path.ends_with(".tt") {
                continue;
            }
            let set = TextureSet::parse(
                &self.archive[entry.offset as usize..(entry.offset + entry.length) as usize],
            )
            .map_err(|e| format!("{}: {e}", entry.path))?;
            for (i, texture) in set.textures.iter().enumerate() {
                let name = format!("{}[{i}]", entry.path);
                let pixels = crate::texture::loader_pixels(texture);
                visit(Texture {
                    name: &name,
                    width: texture.width,
                    height: texture.height,
                    rgba: &pixels,
                })?;
                // Native cache-hit materials (e.g. the daylight facade's
                // secondary texture) retain the archived pixels unchanged.
                if pixels != texture.texels {
                    visit(Texture {
                        name: &format!("{name} (cache hit)"),
                        width: texture.width,
                        height: texture.height,
                        rgba: texture.texels,
                    })?;
                }
            }
        }
        // Each layer registers a different subset, affecting the atlas bytes.
        // Use the same functions as the scene callers, including their prefix
        // registrations and dedicated pages. Also retain cached tree pages.
        for (name, load) in [
            ("scenery", scene_assets::scenery_textures as SceneLoader),
            ("static details", scene_assets::static_detail_textures),
            ("people", scene_assets::people_textures),
            ("vehicles", scene_assets::vehicle_textures),
            ("transport", scene_assets::transport_textures),
            ("auction", scene_assets::auction_textures),
            ("results", scene_assets::result_textures),
            ("tutor", scene_assets::tutor_textures),
        ] {
            let records = load(&image, &index, self.archive, 1280)?;
            let (pages, _) = scene_assets::scenery_pages(&records)?;
            emit_pages(name, pages, visit)?;
            if name == "scenery" {
                let (pages, _) = scene_assets::cached_scenery_pages(&records)?;
                emit_pages("cached tree scenery", pages, visit)?;
            }
        }
        // Celestial billboards use the font/panel prefix alone, packed with
        // the same group and padding as render_scene's sky path.
        let panels = crate::panels::FontPanels::from_v14(&image, &index, self.archive, 1280)?;
        let records: Vec<_> = panels
            .textures
            .into_iter()
            .map(|texture| scene_assets::SceneryTexture {
                name: None,
                texture,
                group: 0,
                padding: 1,
                dedicated: false,
            })
            .collect();
        emit_pages(
            "sky panels",
            scene_assets::scenery_pages(&records)?.0,
            visit,
        )?;

        let path = "gamedata2/GenericTextures/textures.gtd";
        let entry = index
            .find(path)
            .ok_or("missing landlord medallion textures")?;
        let set = TextureSet::parse(
            &self.archive[entry.offset as usize..(entry.offset + entry.length) as usize],
        )
        .map_err(|e| e.to_string())?;
        emit_pages(
            "landlord medallions",
            scene_assets::landlord_medallion_pages(&set)?.0,
            visit,
        )?;

        let entry = index
            .find("gamedata2/roads/roads.tm")
            .ok_or("missing roads mesh")?;
        let mesh = crate::mesh::CachedMesh::parse(
            &self.archive[entry.offset as usize..(entry.offset + entry.length) as usize],
        )?;
        let widths = mesh
            .parts
            .iter()
            .map(|part| {
                let name = mesh
                    .texture_names
                    .get(usize::from(part.texture))
                    .ok_or("road material outside name table")?;
                let path = format!("gamedata2/roads/{name}");
                let entry = index
                    .find(&path)
                    .or_else(|| index.find(name))
                    .ok_or("missing road texture")?;
                let set = TextureSet::parse(
                    &self.archive[entry.offset as usize..(entry.offset + entry.length) as usize],
                )
                .map_err(|e| e.to_string())?;
                Ok(set.textures.first().ok_or("empty road texture")?.width)
            })
            .collect::<Result<Vec<_>, String>>()?;
        let widths: [u32; 2] = widths
            .try_into()
            .map_err(|_| "roads mesh must have two pages")?;
        let mut roads = crate::road_textures::Loader::default();
        for era in 0..=crate::road_textures::LAST_ERA {
            let pages = roads.pages(&self.assets.join("Standard/roadtextures"), era, widths)?;
            for (i, rgba) in pages.iter().enumerate() {
                visit(Texture {
                    name: &crate::road_textures::file_names(era)[i],
                    width: widths[i],
                    height: widths[i],
                    rgba,
                })?;
            }
        }
        Ok(())
    }
}

type SceneLoader = for<'a, 'b> fn(
    &PeImage<'b>,
    &ArchiveIndex,
    &'a [u8],
    u32,
) -> Result<Vec<scene_assets::SceneryTexture<'a>>, String>;

fn emit_pages(
    name: &str,
    pages: Vec<scene_assets::SceneryPage>,
    visit: &mut dyn FnMut(Texture<'_>) -> Result<(), String>,
) -> Result<(), String> {
    for (i, page) in pages.iter().enumerate() {
        visit(Texture {
            name: &format!("{name} atlas[{i}]"),
            width: page.side,
            height: page.side,
            rgba: &page.rgba,
        })?;
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub enum Scaler {
    Dump,
    Mmpx,
    Lanczos { factor: u32 },
    External { command: String, factor: u32 },
}

impl Scaler {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Lanczos { factor } if !matches!(factor, 2 | 4) => {
                Err("lanczos requires --factor 2 or 4".into())
            }
            Self::External { command, factor } => {
                if *factor == 0 {
                    return Err("external --factor must be a positive integer".into());
                }
                if !command.contains("{in}") || !command.contains("{out}") {
                    return Err("--external must contain both {in} and {out} placeholders".into());
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn factor(&self) -> u32 {
        match self {
            Self::Dump => 1,
            Self::Mmpx => 2,
            Self::Lanczos { factor } | Self::External { factor, .. } => *factor,
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Dump => "original".into(),
            Self::Mmpx => "mmpx 2x".into(),
            Self::Lanczos { factor } => format!("lanczos {factor}x"),
            Self::External { factor, .. } => format!("external {factor}x"),
        }
    }
}

/// Write key-named PNGs and a tab-separated manifest beneath the profile root.
/// Each completed file is published by rename; failed external commands leave
/// no partial PNG or scratch inputs. Already completed overrides remain usable.
pub fn export(
    source: &impl TextureSource,
    profile: &Path,
    scaler: &Scaler,
) -> Result<usize, String> {
    scaler.validate()?;
    let directory = profile.join("texture-overrides");
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let scratch = TemporaryDirectory::new(&directory)?;
    let manifest_path = scratch.0.join("manifest.txt");
    let mut manifest = BufWriter::new(File::create(&manifest_path).map_err(|e| e.to_string())?);
    writeln!(manifest, "# {NOTICE}\nkey\tsource\toriginal size\tscaler")
        .map_err(|e| e.to_string())?;
    let mut seen = HashSet::new();
    source.enumerate(&mut |texture| {
        validate_pixels(texture.width, texture.height, texture.rgba)?;
        let key = crate::texture_override::key(texture.width, texture.height, texture.rgba);
        if seen.insert(key.clone()) {
            let scaled = scale(&texture, scaler, &scratch.0)
                .map_err(|e| format!("{}: {e}", texture.name))?;
            let pending = scratch.0.join("complete.png");
            write_png(&pending, &scaled)?;
            fs::rename(&pending, directory.join(format!("{key}.png")))
                .map_err(|e| e.to_string())?;
        }
        let name = texture.name.replace(['\t', '\r', '\n'], " ");
        writeln!(
            manifest,
            "{key}\t{name}\t{}x{}\t{}",
            texture.width,
            texture.height,
            scaler.label()
        )
        .map_err(|e| e.to_string())
    })?;
    manifest.flush().map_err(|e| e.to_string())?;
    drop(manifest);
    fs::rename(manifest_path, directory.join("manifest.txt")).map_err(|e| e.to_string())?;
    Ok(seen.len())
}

fn validate_pixels(width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let length = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|n| n.checked_mul(4));
    if width == 0 || height == 0 || length.and_then(|n| usize::try_from(n).ok()) != Some(rgba.len())
    {
        return Err("texture must contain tightly packed nonempty RGBA8 pixels".into());
    }
    Ok(())
}

fn scale(texture: &Texture<'_>, scaler: &Scaler, scratch: &Path) -> Result<RgbaImage, String> {
    let factor = scaler.factor();
    let width = texture
        .width
        .checked_mul(factor)
        .ok_or("scaled width overflow")?;
    let height = texture
        .height
        .checked_mul(factor)
        .ok_or("scaled height overflow")?;
    // Bound dimensions before allocation or invoking an external command.
    if width > 32768 || height > 32768 {
        return Err("scaled texture exceeds 32768 pixels on an axis".into());
    }
    let original = RgbaImage::from_raw(texture.width, texture.height, texture.rgba.to_vec())
        .ok_or("invalid RGBA length")?;
    let mut result = match scaler {
        Scaler::Dump => return Ok(original),
        Scaler::Mmpx => RgbaImage::from_raw(
            width,
            height,
            crate::mmpx::scale2x(texture.width, texture.height, texture.rgba),
        )
        .ok_or("MMPX output length")?,
        Scaler::Lanczos { .. } => {
            image::imageops::resize(&original, width, height, FilterType::Lanczos3)
        }
        Scaler::External { command, .. } => {
            let input = scratch.join("input.png");
            let output = scratch.join("output.png");
            write_png(&input, &original)?;
            // Never accept the previous texture's output after a broken tool.
            if output.exists() {
                fs::remove_file(&output).map_err(|e| e.to_string())?;
            }
            run_external(command, &input, &output)?;
            let (mut result, has_alpha) = read_png(&output)?;
            if result.dimensions() != (width, height) {
                return Err(format!(
                    "external output is {}x{}, expected {width}x{height} for --factor {factor}",
                    result.width(),
                    result.height()
                ));
            }
            let dropped_alpha = !has_alpha
                || (original.pixels().any(|pixel| pixel[3] != 255)
                    && result.pixels().all(|pixel| pixel[3] == 255));
            if dropped_alpha {
                let alpha = GrayImage::from_fn(texture.width, texture.height, |x, y| {
                    image::Luma([original.get_pixel(x, y)[3]])
                });
                let alpha = image::imageops::resize(&alpha, width, height, FilterType::Lanczos3);
                for (pixel, alpha) in result.pixels_mut().zip(alpha.pixels()) {
                    pixel[3] = alpha[0];
                }
            }
            result
        }
    };
    if texture
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .all(|p| matches!(p[3], 0 | 255))
    {
        for pixel in result.pixels_mut() {
            pixel[3] = if pixel[3] >= 128 { 255 } else { 0 };
        }
    }
    Ok(result)
}

fn run_external(template: &str, input: &Path, output: &Path) -> Result<(), String> {
    // Placeholders expand through environment variables inside quotes, so
    // paths containing whitespace or shell metacharacters remain data.
    #[cfg(not(windows))]
    let mut command = {
        let script = template
            .replace("{in}", "\"$OPENMT_TEXTURE_IN\"")
            .replace("{out}", "\"$OPENMT_TEXTURE_OUT\"");
        let mut command = Command::new("sh");
        command.args(["-c", &script]);
        command
    };
    #[cfg(windows)]
    let mut command = {
        let script = template
            .replace("{in}", "\"%OPENMT_TEXTURE_IN%\"")
            .replace("{out}", "\"%OPENMT_TEXTURE_OUT%\"");
        let mut command = Command::new("cmd");
        command.args(["/D", "/V:OFF", "/S", "/C", &script]);
        command
    };
    let status = command
        .env("OPENMT_TEXTURE_IN", input)
        .env("OPENMT_TEXTURE_OUT", output)
        .status()
        .map_err(|e| format!("cannot launch external upscaler: {e}"))?;
    if !status.success() {
        return Err(format!(
            "external upscaler failed ({status}); check that the player-installed command exists and its arguments are correct"
        ));
    }
    if !output.is_file() {
        return Err("external upscaler did not write {out}".into());
    }
    Ok(())
}

fn write_png(path: &Path, image: &RgbaImage) -> Result<(), String> {
    let file = BufWriter::new(File::create(path).map_err(|e| e.to_string())?);
    let mut encoder = png::Encoder::new(file, image.width(), image.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .map_err(|e| e.to_string())?
        .write_image_data(image.as_raw())
        .map_err(|e| e.to_string())
}

fn read_png(path: &Path) -> Result<(RgbaImage, bool), String> {
    let mut decoder =
        png::Decoder::new(BufReader::new(File::open(path).map_err(|e| e.to_string())?));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    if reader.info().width > 32768 || reader.info().height > 32768 {
        return Err("external output dimensions are too large".into());
    }
    let mut pixels = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or("external PNG size overflow")?
    ];
    let info = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    pixels.truncate(info.buffer_size());
    let has_alpha = matches!(
        info.color_type,
        png::ColorType::Rgba | png::ColorType::GrayscaleAlpha
    );
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::Rgb => pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect(),
        png::ColorType::Grayscale => pixels.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        png::ColorType::GrayscaleAlpha => pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[v, a]| [v, v, v, a])
            .collect(),
        _ => return Err("unsupported external PNG color type".into()),
    };
    Ok((
        RgbaImage::from_raw(info.width, info.height, rgba).ok_or("external PNG length")?,
        has_alpha,
    ))
}

struct TemporaryDirectory(PathBuf);
impl TemporaryDirectory {
    fn new(root: &Path) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = root.join(format!(
                ".upscale-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}
impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeSource(Vec<u8>);
    impl TextureSource for FakeSource {
        fn enumerate(
            &self,
            visit: &mut dyn FnMut(Texture<'_>) -> Result<(), String>,
        ) -> Result<(), String> {
            for name in ["synthetic\tcutout", "duplicate"] {
                visit(Texture {
                    name,
                    width: 2,
                    height: 2,
                    rgba: &self.0,
                })?;
            }
            Ok(())
        }
    }
    fn source(alpha: [u8; 4]) -> FakeSource {
        FakeSource(alpha.into_iter().flat_map(|a| [31, 113, 207, a]).collect())
    }
    fn temporary() -> TemporaryDirectory {
        TemporaryDirectory::new(&crate::fixtures::scratch("TEXTURE_UPSCALE")).unwrap()
    }
    fn output(profile: &Path, source: &FakeSource) -> PathBuf {
        profile.join("texture-overrides").join(format!(
            "{}.png",
            crate::texture_override::key(2, 2, &source.0)
        ))
    }
    fn assert_accepted(profile: &Path, source: &FakeSource, factor: u32) -> RgbaImage {
        let path = output(profile, source);
        let (image, alpha) = read_png(&path).unwrap();
        assert!(alpha);
        assert_eq!(image.dimensions(), (2 * factor, 2 * factor));
        #[cfg(feature = "graphics")]
        {
            let index =
                crate::texture_override::OverrideIndex::new(profile.join("texture-overrides"));
            let accepted = index
                .lookup(2, 2, &source.0, 8192)
                .expect("engine must accept generated override");
            assert_eq!((accepted.width, accepted.height), image.dimensions());
            assert_eq!(accepted.rgba, *image.as_raw());
        }
        let names: Vec<_> = fs::read_dir(profile.join("texture-overrides"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 2, "only PNG and manifest remain; no temp PNGs");
        image
    }

    #[test]
    fn builtins_write_original_keys_and_loader_accepted_dimensions() {
        let source = source([0, 255, 255, 0]);
        for scaler in [
            Scaler::Dump,
            Scaler::Mmpx,
            Scaler::Lanczos { factor: 2 },
            Scaler::Lanczos { factor: 4 },
        ] {
            let profile = temporary();
            assert_eq!(export(&source, &profile.0, &scaler).unwrap(), 1);
            let image = assert_accepted(&profile.0, &source, scaler.factor());
            assert!(image.pixels().all(|p| matches!(p[3], 0 | 255)));
            if matches!(scaler, Scaler::Dump) {
                assert_eq!(*image.as_raw(), source.0);
            }
            let manifest =
                fs::read_to_string(profile.0.join("texture-overrides/manifest.txt")).unwrap();
            assert!(manifest.contains(NOTICE));
            assert!(manifest.contains(&format!("\tsynthetic cutout\t2x2\t{}", scaler.label())));
            assert!(manifest.contains("\tduplicate\t2x2\t"));
            // Re-running updates existing cache files rather than failing.
            assert_eq!(export(&source, &profile.0, &scaler).unwrap(), 1);
        }
    }

    #[test]
    fn smooth_alpha_is_not_rethresholded() {
        let source = source([0, 80, 180, 255]);
        let profile = temporary();
        export(&source, &profile.0, &Scaler::Lanczos { factor: 2 }).unwrap();
        assert!(
            assert_accepted(&profile.0, &source, 2)
                .pixels()
                .any(|p| !matches!(p[3], 0 | 255))
        );
    }

    /// Invoked by the scratch script in a fresh copy of this test process;
    /// uses our PNG/image dependencies, with no Python/Pillow/ImageMagick dependency.
    #[test]
    fn external_helper() {
        let Some(input) = std::env::var_os("OPENMT_TEST_UPSCALE_INPUT") else {
            return;
        };
        let (image, _) = read_png(Path::new(&input)).unwrap();
        let factor: u32 = std::env::var("OPENMT_TEST_UPSCALE_FACTOR")
            .unwrap()
            .parse()
            .unwrap();
        let mut scaled = image::imageops::resize(
            &image,
            image.width() * factor,
            image.height() * factor,
            FilterType::Nearest,
        );
        let output = std::env::var_os("OPENMT_TEST_UPSCALE_OUTPUT").unwrap();
        if std::env::var_os("OPENMT_TEST_UPSCALE_RGB").is_some() {
            let mut encoder = png::Encoder::new(
                File::create(output).unwrap(),
                scaled.width(),
                scaled.height(),
            );
            encoder.set_color(png::ColorType::Rgb);
            let rgb: Vec<_> = scaled.pixels().flat_map(|p| p.0[..3].to_vec()).collect();
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&rgb)
                .unwrap();
        } else {
            if std::env::var_os("OPENMT_TEST_UPSCALE_OPAQUE").is_some() {
                for pixel in scaled.pixels_mut() {
                    pixel[3] = 255;
                }
            }
            write_png(Path::new(&output), &scaled).unwrap();
        }
    }

    #[cfg(unix)]
    fn external_script(scratch: &Path, factor: u32, mode: &str) -> String {
        let script = scratch.join("nearest resize.sh");
        // Paths are supplied as arguments, including whitespace and shell
        // metacharacters. The script mimics a separately installed upscaler.
        fs::write(&script, format!("#!/bin/sh\nexport OPENMT_TEST_UPSCALE_INPUT=\"$2\"\nexport OPENMT_TEST_UPSCALE_OUTPUT=\"$3\"\nexport OPENMT_TEST_UPSCALE_FACTOR={factor}\n{}exec \"$1\" --exact texture_upscale::tests::external_helper --nocapture\n", match mode { "rgb" => "export OPENMT_TEST_UPSCALE_RGB=1\n", "opaque" => "export OPENMT_TEST_UPSCALE_OPAQUE=1\n", _ => "" })).unwrap();
        fn quote(path: &Path) -> String {
            format!("'{}'", path.to_str().unwrap().replace('\'', "'\\''"))
        }
        format!(
            "sh {} {} {{in}} {{out}}",
            quote(&script),
            quote(&std::env::current_exe().unwrap())
        )
    }

    #[cfg(unix)]
    #[test]
    fn external_script_nearest_2x_is_accepted_and_rgb_recovers_alpha() {
        let scripts = temporary();
        for mode in ["rgba", "rgb", "opaque"] {
            for alpha in [[0, 255, 255, 0], [0, 80, 180, 255]] {
                let source = source(alpha);
                let profile = temporary();
                let profile = profile.0.join("space ' $value ; directory");
                let command = external_script(&scripts.0, 2, mode);
                export(&source, &profile, &Scaler::External { command, factor: 2 }).unwrap();
                let image = assert_accepted(&profile, &source, 2);
                assert_eq!(image.get_pixel(0, 0)[3], 0);
                assert_eq!(image.get_pixel(3, 3)[3], alpha[3]);
                if alpha[1] == 255 {
                    assert!(image.pixels().all(|p| matches!(p[3], 0 | 255)));
                } else {
                    assert!(image.pixels().any(|p| !matches!(p[3], 0 | 255)));
                }
                if mode == "rgba" {
                    assert_eq!(
                        image,
                        image::imageops::resize(
                            &RgbaImage::from_raw(2, 2, source.0.clone()).unwrap(),
                            4,
                            4,
                            FilterType::Nearest
                        )
                    );
                }
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn external_failure_or_wrong_factor_does_not_publish_and_cleans_scratch() {
        let scripts = temporary();
        for command in [
            "openmt-nonexistent-upscaler-668 {in} {out}".into(),
            "true {in} {out}".into(),
            external_script(&scripts.0, 1, "rgba"),
        ] {
            let profile = temporary();
            let error = export(
                &source([0, 255, 255, 0]),
                &profile.0,
                &Scaler::External { command, factor: 2 },
            )
            .unwrap_err();
            assert!(
                error.contains("external upscaler") || error.contains("expected 4x4"),
                "{error}"
            );
            assert_eq!(
                fs::read_dir(profile.0.join("texture-overrides"))
                    .unwrap()
                    .count(),
                0
            );
        }
    }

    #[test]
    fn invalid_inputs_fail_before_scaling() {
        let profile = temporary();
        assert!(export(&FakeSource(vec![0; 3]), &profile.0, &Scaler::Mmpx).is_err());
        assert!(
            Scaler::External {
                command: "tool {in}".into(),
                factor: 2
            }
            .validate()
            .is_err()
        );
        assert!(
            Scaler::External {
                command: "tool {in} {out}".into(),
                factor: 0
            }
            .validate()
            .is_err()
        );
        assert!(Scaler::Lanczos { factor: 3 }.validate().is_err());
    }
}

//! Player-local PNG replacements for GPU textures. Original CPU pixels remain untouched.

use sha2::{Digest, Sha256};

/// Shared with tools that produce `<key>.png`: dimensions are u32 little endian,
/// followed by the original, decoded RGBA bytes. No file or pixel normalization.
pub fn key(width: u32, height: u32, rgba: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(width.to_le_bytes());
    digest.update(height.to_le_bytes());
    digest.update(rgba);
    format!("{:x}", digest.finalize())
}

#[cfg(feature = "graphics")]
pub use loader::OverrideIndex;

#[cfg(feature = "graphics")]
mod loader {
    use std::{
        cell::RefCell,
        collections::{HashMap, HashSet},
        fs::File,
        io::{self, BufReader},
        path::{Path, PathBuf},
    };

    pub(crate) struct OverrideTexture {
        pub width: u32,
        pub height: u32,
        pub rgba: Vec<u8>,
    }

    /// A startup snapshot of candidate filenames. Missing/empty directories need
    /// no hashing, file opens or per-texture filesystem probes during rendering.
    /// The engine only reads these files; it never creates the directory.
    pub struct OverrideIndex {
        files: HashMap<String, PathBuf>,
        rejected: RefCell<HashSet<String>>,
    }

    trait Directory {
        fn list(&self) -> io::Result<Vec<PathBuf>>;
    }

    impl Directory for &Path {
        fn list(&self) -> io::Result<Vec<PathBuf>> {
            std::fs::read_dir(self)?
                .map(|entry| entry.map(|entry| entry.path()))
                .collect()
        }
    }

    impl OverrideIndex {
        /// Only the enabled setting may enumerate the directory. Original must
        /// use this gate (or leave the renderer's index unset).
        pub fn for_setting(enabled: bool, directory: impl AsRef<Path>) -> Option<Self> {
            Self::with_directory(enabled, directory.as_ref())
        }

        pub fn new(directory: impl AsRef<Path>) -> Self {
            Self::with_directory(true, directory.as_ref()).unwrap()
        }

        fn with_directory(enabled: bool, directory: impl Directory) -> Option<Self> {
            if !enabled {
                return None;
            }
            let paths = match directory.list() {
                Ok(paths) => paths,
                Err(error) => {
                    if error.kind() != io::ErrorKind::NotFound {
                        eprintln!("texture overrides: cannot list directory: {error}");
                    }
                    Vec::new()
                }
            };
            let files = paths
                .into_iter()
                .filter_map(|path| {
                    if path.extension()?.to_str()? != "png" {
                        return None;
                    }
                    let key = path.file_stem()?.to_str()?;
                    if key.len() != 64
                        || !key
                            .bytes()
                            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                    {
                        return None;
                    }
                    Some((key.to_owned(), path))
                })
                .collect();
            Some(Self {
                files,
                rejected: RefCell::default(),
            })
        }

        pub(crate) fn lookup(
            &self,
            width: u32,
            height: u32,
            rgba: &[u8],
            max_dimension: u32,
        ) -> Option<OverrideTexture> {
            if self.files.is_empty() {
                return None;
            }
            let key = super::key(width, height, rgba);
            let path = self.files.get(&key)?;
            if self.rejected.borrow().contains(&key) {
                return None;
            }
            match load(path, width, height, max_dimension) {
                Ok(image) => Some(image),
                Err(error) => {
                    if self.rejected.borrow_mut().insert(key.clone()) {
                        eprintln!("texture override {key}: {error}; using original");
                    }
                    None
                }
            }
        }
    }

    fn load(
        path: &Path,
        width: u32,
        height: u32,
        max_dimension: u32,
    ) -> Result<OverrideTexture, String> {
        let mut decoder =
            png::Decoder::new(BufReader::new(File::open(path).map_err(|e| e.to_string())?));
        // Accept 16-bit RGB/RGBA too, reducing to the renderer's eight-bit channels.
        decoder.set_transformations(png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let info = reader.info();
        let (new_width, new_height) = (info.width, info.height);
        if !matches!(info.color_type, png::ColorType::Rgb | png::ColorType::Rgba) {
            return Err("PNG must be RGB or RGBA".into());
        }
        if width == 0
            || height == 0
            || new_width < width
            || new_height < height
            || !new_width.is_multiple_of(width)
            || !new_height.is_multiple_of(height)
            || new_width / width != new_height / height
        {
            return Err("dimensions must use the same positive integer scale on both axes".into());
        }
        if new_width > max_dimension || new_height > max_dimension {
            return Err("dimensions exceed the device texture limit".into());
        }
        let size = reader
            .output_buffer_size()
            .ok_or("PNG length exceeds host size")?;
        let mut pixels = vec![0; size];
        let output = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
        pixels.truncate(output.buffer_size());
        let rgba = if output.color_type == png::ColorType::Rgb {
            pixels
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|&[r, g, b]| [r, g, b, 255])
                .collect()
        } else {
            pixels
        };
        Ok(OverrideTexture {
            width: new_width,
            height: new_height,
            rgba,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::texture_override::{key, test_support::TempDirectory};

        #[test]
        fn disabled_never_touches_directory() {
            struct Untouchable;
            impl Directory for Untouchable {
                fn list(&self) -> io::Result<Vec<PathBuf>> {
                    panic!("Original must never access the override filesystem")
                }
            }
            assert!(OverrideIndex::with_directory(false, Untouchable).is_none());
        }

        #[test]
        fn accepts_integer_scales_and_rgb_or_rgba() {
            let dir = TempDirectory::new();
            let original = [255; 4 * 2 * 4];
            let key = key(4, 2, &original);
            for scale in [1, 2, 3] {
                for color in [png::ColorType::Rgb, png::ColorType::Rgba] {
                    let pixels = vec![73; 4 * 2 * scale * scale * color.samples()];
                    dir.png(&key, (4 * scale) as u32, (2 * scale) as u32, color, &pixels);
                    let index = OverrideIndex::new(&dir.0);
                    let image = index.lookup(4, 2, &original, 64).unwrap();
                    assert_eq!(
                        (image.width, image.height),
                        ((4 * scale) as u32, (2 * scale) as u32)
                    );
                    let expected = if color == png::ColorType::Rgb {
                        [73, 73, 73, 255]
                    } else {
                        [73; 4]
                    };
                    assert!(
                        image
                            .rgba
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .all(|pixel| *pixel == expected)
                    );
                }
            }
        }

        #[test]
        fn rejects_invalid_images_once_per_key() {
            let dir = TempDirectory::new();
            let original = [255; 4 * 2 * 4];
            let key = key(4, 2, &original);
            for (width, height, color, limit) in [
                (6, 3, png::ColorType::Rgba, 64), // fractional 1.5x
                (8, 6, png::ColorType::Rgba, 64), // scales differ
                (2, 1, png::ColorType::Rgba, 64), // downscaled
                (12, 6, png::ColorType::Rgba, 8), // device limit
                (8, 4, png::ColorType::Grayscale, 64),
            ] {
                dir.png(
                    &key,
                    width,
                    height,
                    color,
                    &vec![31; width as usize * height as usize * color.samples()],
                );
                let index = OverrideIndex::new(&dir.0);
                assert!(index.lookup(4, 2, &original, limit).is_none());
                assert_eq!(index.rejected.borrow().len(), 1);
                // Repairing the file doesn't retry or warn until a new startup index.
                dir.png(&key, 8, 4, png::ColorType::Rgba, &[255; 8 * 4 * 4]);
                assert!(index.lookup(4, 2, &original, limit).is_none());
                assert_eq!(index.rejected.borrow().len(), 1);
            }
            std::fs::write(dir.0.join(format!("{key}.png")), b"not a PNG").unwrap();
            assert!(
                OverrideIndex::new(&dir.0)
                    .lookup(4, 2, &original, 64)
                    .is_none()
            );
        }

        #[test]
        fn directory_snapshot_is_read_only_and_not_refreshed() {
            let dir = TempDirectory::new();
            let missing = dir.0.join("missing");
            let index = OverrideIndex::new(&missing);
            assert!(!missing.exists());
            assert!(index.lookup(1, 1, &[255; 4], 64).is_none());
            let original = [255; 4];
            let key = key(1, 1, &original);
            let empty = OverrideIndex::new(&dir.0);
            dir.png(&key, 2, 2, png::ColorType::Rgba, &[0; 16]);
            assert!(empty.lookup(1, 1, &original, 64).is_none());
            let populated = OverrideIndex::new(&dir.0);
            let before = std::fs::read(dir.0.join(format!("{key}.png"))).unwrap();
            assert!(populated.lookup(1, 1, &original, 64).is_some());
            assert_eq!(
                before,
                std::fs::read(dir.0.join(format!("{key}.png"))).unwrap()
            );
            assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
        }
    }
}

#[cfg(all(test, feature = "graphics"))]
pub(crate) mod test_support {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    pub(crate) struct TempDirectory(pub PathBuf);

    impl TempDirectory {
        pub fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = crate::fixtures::scratch("TEXTURE_OVERRIDES");
            let path = root.join(format!(
                "{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }

        pub fn png(
            &self,
            key: &str,
            width: u32,
            height: u32,
            color: png::ColorType,
            pixels: &[u8],
        ) {
            let file = File::create(self.0.join(format!("{key}.png"))).unwrap();
            let mut encoder = png::Encoder::new(file, width, height);
            encoder.set_color(color);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(pixels)
                .unwrap();
        }
    }

    use std::fs::File;

    impl Drop for TempDirectory {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn key_matches_known_sha256() {
        assert_eq!(
            super::key(1, 1, &[0x12, 0x34, 0x56, 0x78]),
            "b2e753bc448c8756a8137f84da56a8057e17513d8cc5f1a9f5a4f55033c67c2c"
        );
        assert_ne!(super::key(1, 2, &[0; 8]), super::key(2, 1, &[0; 8]));
        assert_ne!(super::key(1, 1, &[0; 4]), super::key(1, 1, &[1; 4]));
    }
}
